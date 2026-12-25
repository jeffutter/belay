//! What the commands do, apart from the command line: no argument parsing and no
//! output. A second adapter could call these functions as they are.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use belay_core::{
    Caller, Categorize, Category, Progress, Render, Report, Role, Status, Style, Warning,
};
use belay_sqlite::rusqlite::{self, Connection, OptionalExtension, Row, params};
use belay_sqlite::{Database, write};
use schemars::JsonSchema;
use serde::Serialize;
use thiserror::Error;

/// How long `wait` sleeps between two looks at the database.
const POLL: Duration = Duration::from_millis(100);

pub const DB: Database = Database {
    migrations: &["CREATE TABLE notes (
    name TEXT PRIMARY KEY,
    body TEXT NOT NULL,
    revision INTEGER NOT NULL,
    sealed INTEGER NOT NULL DEFAULT 0 CHECK (sealed IN (0, 1)),
    author TEXT NOT NULL,
    project_root TEXT
);"],
    setup: |_| Ok(()),
};

const COLUMNS: &str = "name, body, revision, sealed, author, project_root";

/// What a call acts with.
pub struct Ctx {
    pub caller: Caller,
    /// The caller's directory. Only [`put`] reads it.
    pub cwd: PathBuf,
    /// The database file.
    pub db: PathBuf,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Note {
    pub name: String,
    pub body: String,
    /// How many times the note has been written.
    pub revision: u32,
    pub sealed: bool,
    pub author: String,
    /// The root checkout of the repository the note was last written from.
    pub project_root: Option<String>,
    /// What a write could not do. Not part of the result.
    #[serde(skip)]
    pub warnings: Vec<Warning>,
}

impl Report for Note {
    fn status(&self) -> Status {
        Status::Done
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
}

impl Note {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Note> {
        Ok(Note {
            name: row.get(0)?,
            body: row.get(1)?,
            revision: row.get(2)?,
            sealed: row.get(3)?,
            author: row.get(4)?,
            project_root: row.get(5)?,
            warnings: Vec::new(),
        })
    }
}

impl Render for Note {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, _: &Style) -> String {
        let sealed = if self.sealed { ", sealed" } else { "" };
        format!(
            "{} (revision {}{sealed})\n{}",
            self.name, self.revision, self.body
        )
    }
}

#[derive(Debug, Serialize, JsonSchema, belay_core::Report)]
#[report(done)]
pub struct Notes {
    pub notes: Vec<Note>,
}

impl Render for Notes {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, _: &Style) -> String {
        if self.notes.is_empty() {
            return "no notes".to_owned();
        }
        let line = |note: &Note| {
            let sealed = if note.sealed { " sealed" } else { "" };
            format!("{} {}{sealed}", note.name, note.revision)
        };
        self.notes.iter().map(line).collect::<Vec<_>>().join("\n")
    }
}

/// How a wait ended.
#[derive(Debug, Serialize)]
pub struct Waited {
    /// The note as last read. `None` when there is none.
    pub note: Option<Note>,
    pub timed_out: bool,
}

impl Report for Waited {
    fn status(&self) -> Status {
        if self.timed_out {
            Status::TimedOut
        } else {
            Status::Done
        }
    }

    fn warnings(&self) -> &[Warning] {
        &[]
    }
}

impl Render for Waited {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, style: &Style) -> String {
        let note = self
            .note
            .as_ref()
            .map_or_else(|| "no note".to_owned(), |note| note.text(style));
        if self.timed_out {
            format!("timed out\n{note}")
        } else {
            note
        }
    }
}

#[derive(Debug, Error)]
pub enum Error {
    #[error(transparent)]
    Db(#[from] belay_sqlite::Error),
    #[error(transparent)]
    Git(#[from] belay_git::Error),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Refused(String),
    #[error("{0}")]
    NotFound(String),
}

/// Through [`belay_sqlite::Error`], so that a locked database stays `busy`.
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Db(error.into())
    }
}

impl Categorize for Error {
    fn category(&self) -> Category {
        match self {
            Self::Db(error) => error.category(),
            Self::Git(error) => error.category(),
            Self::Conflict(_) => Category::Conflict,
            Self::Refused(_) => Category::Refused,
            Self::NotFound(_) => Category::NotFound,
        }
    }
}

/// All notes, by name.
pub fn list(ctx: &Ctx) -> Result<Notes, Error> {
    let conn = DB.open(&ctx.db)?;
    let mut statement = conn.prepare(&format!("SELECT {COLUMNS} FROM notes ORDER BY name"))?;
    let notes = statement
        .query_map([], Note::from_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Notes { notes })
}

pub struct PutInput {
    pub name: String,
    pub body: String,
    /// The revision the caller read, 0 for a new note.
    pub base: u32,
}

/// Writes a note, unless it is sealed or has changed since the caller read it.
pub fn put(ctx: &Ctx, input: PutInput) -> Result<Note, Error> {
    // Before the transaction, which must not wait for another program.
    // The root is only recorded, so a git that refuses the directory does not
    // stop the write.
    let mut warnings = Vec::new();
    let project_root = match belay_git::detect(&ctx.cwd) {
        Ok(scope) => scope.root().map(|root| root.to_string_lossy().into_owned()),
        Err(error @ belay_git::Error::Git { .. }) => {
            warnings.push(Warning(format!("project root not recorded: {error}")));
            None
        }
        Err(error) => return Err(error.into()),
    };
    let mut conn = DB.open(&ctx.db)?;
    write(&mut conn, |tx| {
        let current = find(tx, &input.name)?;
        if current.as_ref().is_some_and(|note| note.sealed) {
            return Err(Error::Refused(format!("note `{}` is sealed", input.name)));
        }
        let revision = current.map_or(0, |note| note.revision);
        if revision != input.base {
            return Err(Error::Conflict(format!(
                "note `{}` is at revision {revision}, not {}",
                input.name, input.base
            )));
        }
        let note = Note {
            name: input.name,
            body: input.body,
            revision: revision + 1,
            sealed: false,
            author: ctx.caller.author.clone(),
            project_root,
            warnings,
        };
        tx.execute(
            "INSERT INTO notes (name, body, revision, author, project_root) \
             VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT (name) DO UPDATE SET body = excluded.body, \
             revision = excluded.revision, author = excluded.author, \
             project_root = excluded.project_root",
            params![
                note.name,
                note.body,
                note.revision,
                note.author,
                note.project_root
            ],
        )?;
        Ok(note)
    })
}

/// Closes a note to further writes. Only the human role may.
pub fn seal(ctx: &Ctx, name: &str) -> Result<Note, Error> {
    // Before the database is opened, which would create it.
    if ctx.caller.role == Role::Agent {
        return Err(Error::Refused(
            "only the human role may seal a note".to_owned(),
        ));
    }
    let mut conn = DB.open(&ctx.db)?;
    write(&mut conn, |tx| {
        let note = find(tx, name)?.ok_or_else(|| Error::NotFound(format!("no note `{name}`")))?;
        tx.execute("UPDATE notes SET sealed = 1 WHERE name = ?1", [name])?;
        Ok(Note {
            sealed: true,
            ..note
        })
    })
}

pub struct WaitInput {
    pub name: String,
    /// The wait ends when the note's revision is above this.
    pub after: u32,
    pub timeout: Duration,
}

/// Waits for a note to move past a revision. A missing note is at revision 0.
/// Each look at the database is reported to `progress`.
pub async fn wait(ctx: &Ctx, input: WaitInput, progress: &dyn Progress) -> Result<Waited, Error> {
    // Elapsed time is compared with the timeout, because adding a huge timeout
    // to the present moment would overflow.
    let start = Instant::now();
    let mut checks = 0;
    loop {
        let note = find(&DB.open(&ctx.db)?, &input.name)?;
        checks += 1;
        progress.report(checks, None, &format!("waiting for note `{}`", input.name));
        if note
            .as_ref()
            .is_some_and(|note| note.revision > input.after)
        {
            return Ok(Waited {
                note,
                timed_out: false,
            });
        }
        let elapsed = start.elapsed();
        if elapsed >= input.timeout {
            return Ok(Waited {
                note,
                timed_out: true,
            });
        }
        tokio::time::sleep(POLL.min(input.timeout - elapsed)).await;
    }
}

fn find(conn: &Connection, name: &str) -> rusqlite::Result<Option<Note>> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM notes WHERE name = ?1"),
        [name],
        Note::from_row,
    )
    .optional()
}
