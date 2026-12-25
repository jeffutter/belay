//! Where a tool's SQLite database lives, how it is opened and migrated, and how
//! it is written. A tool describes its schema with a [`Database`] and runs every
//! write through [`write()`].

mod migrate;

use std::{
    cell::Cell,
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use belay_core::{Categorize, Category, DatabaseReport, Env, ErrorBody, ToolInfo};
pub use rusqlite;
use rusqlite::{Connection, ErrorCode, OpenFlags, Transaction, TransactionBehavior};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const LOCK_TIMEOUT: Duration = Duration::from_secs(30);
const RETRY: Duration = Duration::from_millis(25);

/// A tool's database schema.
#[derive(Debug, Clone, Copy)]
pub struct Database {
    /// The SQL of each schema step. Item N takes the database from version N to
    /// N + 1, so the length is the version this binary supports.
    ///
    /// A database records only how many steps it has had. Once a step has
    /// shipped, never edit, remove or reorder it: databases that have had it
    /// will not run it again. Change the schema by adding a step at the end.
    ///
    /// A step must not have a `BEGIN`, `COMMIT`, `END` or `ROLLBACK`
    /// statement. All the steps run in one transaction, and a step with one of
    /// these fails the upgrade, which changes nothing. Savepoints and the
    /// `BEGIN ... END` of a trigger are allowed.
    pub migrations: &'static [&'static str],
    /// Runs on each writable connection before WAL mode is set and before any
    /// migration: register the functions the steps call, and set the pragmas
    /// that only work on an empty database. An upgrade replaces any authorizer
    /// set here and then removes it.
    pub setup: fn(&Connection) -> rusqlite::Result<()>,
}

/// Why a database could not be found, opened or written.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("cannot locate the database: set --db, {variable}, XDG_DATA_HOME or HOME")]
    Location { variable: String },
    #[error("cannot create {}", path.display())]
    Directory {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("cannot lock {}", path.display())]
    Lock {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "{} stayed locked: another process is upgrading the database or switching it to WAL mode",
        path.display()
    )]
    LockTimeout { path: PathBuf },
    #[error(
        "database schema version {found} is newer than this binary supports ({supported}); \
         upgrade the program"
    )]
    SchemaTooNew { found: u32, supported: u32 },
    /// The upgrade was rolled back because rows already in the database break a
    /// foreign key. `rows` describes the first of them, one to a line. Rows
    /// that only the upgrade itself would break are [`Error::Migration`].
    #[error(
        "{total} rows in {path} break a foreign key, so it was not upgraded. List them with: \
         sqlite3 {quoted} 'PRAGMA foreign_key_check'. Back the file up, delete or correct those \
         rows, and run the command again.\n{rows}",
        path = path.display(),
        quoted = shell_quote(path)
    )]
    ForeignKeys {
        path: PathBuf,
        total: usize,
        rows: String,
    },
    /// A read-only open needs to create the `-wal` and `-shm` files beside the
    /// database and cannot.
    #[error(
        "cannot read {}: SQLite creates files beside a database in order to read it, so its \
         directory must be writable",
        path.display()
    )]
    ReadOnlyDirectory {
        path: PathBuf,
        #[source]
        source: rusqlite::Error,
    },
    #[error("database busy")]
    Busy(#[source] rusqlite::Error),
    #[error("database error")]
    Sqlite(#[source] rusqlite::Error),
    #[error("migration failed: {0}")]
    Migration(String),
}

/// `path` as one word of a POSIX shell command.
fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

impl Categorize for Error {
    fn category(&self) -> Category {
        match self {
            Self::Busy(_) | Self::LockTimeout { .. } => Category::Busy,
            Self::Location { .. }
            | Self::Directory { .. }
            | Self::Lock { .. }
            | Self::ReadOnlyDirectory { .. }
            | Self::SchemaTooNew { .. }
            | Self::ForeignKeys { .. }
            | Self::Sqlite(_)
            | Self::Migration(_) => Category::Storage,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Busy(error),
            _ => Self::Sqlite(error),
        }
    }
}

/// The database path of `tool`: the first of `flag`, `<PREFIX>_DB`,
/// `$XDG_DATA_HOME/<name>/<name>.db` and
/// `$HOME/.local/share/<name>/<name>.db`. An empty value counts as unset, and a
/// relative `XDG_DATA_HOME` or `HOME` is ignored.
pub fn resolve_path(tool: &ToolInfo, flag: Option<&Path>, env: &Env) -> Result<PathBuf, Error> {
    let variable = format!("{}_DB", tool.env_prefix);
    let stated = flag
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| env.get_os(&variable).map(Path::new));
    if let Some(path) = stated {
        return Ok(path.to_owned());
    }
    match belay_core::xdg_base(env, "XDG_DATA_HOME", ".local/share") {
        Some(base) => Ok(base.join(tool.name).join(format!("{}.db", tool.name))),
        None => Err(Error::Location { variable }),
    }
}

impl Database {
    /// Opens the database for writing, creating it and its directory if needed,
    /// those of the target where `path` is a symbolic link, and brings its
    /// schema up to date. The connection uses WAL mode, enforces foreign keys
    /// and waits 5 seconds on a locked database.
    ///
    /// Where SQLite cannot use WAL, such as through a VFS without shared
    /// memory, this still succeeds: the database keeps its journal mode,
    /// readers and writers then block each other, and every open takes the
    /// migration lock.
    ///
    /// An upgrade, and a switch to WAL mode, holds `<file>.migrate.lock`, where
    /// `<file>` is `path` with symbolic links to the database followed (see
    /// [`belay_core::follow_links`]), so processes that start together run each
    /// step once. An upgrade waits up to 30 seconds for the lock. An open of a
    /// current database that still has to switch gives up after about 5
    /// seconds in all, whether another process holds the lock or the database,
    /// and returns [`Error::LockTimeout`] or [`Error::Busy`].
    ///
    /// An upgrade is all or nothing. A database newer than this binary is
    /// refused before anything is written.
    pub fn open(&self, path: &Path) -> Result<Connection, Error> {
        let started = Instant::now();
        // Opened by the name the lock is built from, so a link that is
        // repointed meanwhile cannot part the two.
        let file = belay_core::follow_links(path);
        if let Some(parent) = file.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|source| Error::Directory {
                path: parent.to_owned(),
                source,
            })?;
        }
        let mut conn = Connection::open(&file)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;

        let mut behind = self.check_not_newer(&conn)? < self.supported();
        let upgrading = behind;
        // A database can be current and still not in WAL mode, such as a
        // copy made with `VACUUM INTO`, and switching it needs the lock too.
        let lock = if behind || journal_mode(&conn)? != "wal" {
            let timeout = if upgrading {
                LOCK_TIMEOUT
            } else {
                BUSY_TIMEOUT.saturating_sub(started.elapsed())
            };
            let lock = migrate::lock_migration(&migrate::lock_path(&file), timeout)?;
            // Another process may have upgraded while this one waited.
            behind = self.check_not_newer(&conn)? < self.supported();
            Some(lock)
        } else {
            None
        };

        // Both stay under the lock, so that processes starting together do not
        // contend for the switch of a new database.
        (self.setup)(&conn)?;
        // An open that does not upgrade spends one budget on the lock and the
        // switch together.
        let deadline = if upgrading {
            Instant::now() + BUSY_TIMEOUT
        } else {
            started + BUSY_TIMEOUT
        };
        switch_to_wal(&mut conn, deadline)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;

        if behind {
            migrate::run(&mut conn, path, self.migrations)?;
        }
        drop(lock);

        conn.pragma_update(None, "foreign_keys", "ON")?;
        Ok(conn)
    }

    /// Opens an existing database for reading. It neither creates nor migrates
    /// the database and does not run `setup`, so an older schema opens as it is.
    /// A newer one is refused. SQLite may still create the `-wal` and `-shm`
    /// files beside it, so the directory must be writable unless another
    /// connection has them there already.
    pub fn open_read_only(&self, path: &Path) -> Result<Connection, Error> {
        let conn = connect_read_only(path)?;
        self.check_not_newer(&conn)
            .map_err(|error| explain_read_only(path, error))?;
        Ok(conn)
    }

    /// The schema version recorded in the database.
    pub fn schema_version(conn: &Connection) -> Result<u32, Error> {
        Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    /// Describes the database for diagnostics. It never fails and creates no
    /// database.
    pub fn report(&self, path: &Path) -> DatabaseReport {
        let supported = self.supported();
        let (schema_version, problem) = if matches!(path.try_exists(), Ok(false)) {
            (None, Some("missing".to_owned()))
        } else {
            let version = connect_read_only(path)
                .and_then(|conn| Self::schema_version(&conn))
                .map_err(|error| explain_read_only(path, error));
            match version {
                Ok(version) => {
                    let problem = if version > supported {
                        Some("newer than supported")
                    } else if version < supported {
                        Some("behind")
                    } else {
                        None
                    };
                    (Some(version), problem.map(str::to_owned))
                }
                Err(error) => (None, Some(ErrorBody::new(&error).message)),
            }
        };
        DatabaseReport {
            path: path.to_string_lossy().into_owned(),
            schema_version,
            supported,
            problem,
        }
    }

    /// The schema version this binary supports.
    fn supported(&self) -> u32 {
        u32::try_from(self.migrations.len()).expect("fewer than 2^32 migrations")
    }

    /// The version of the database, or [`Error::SchemaTooNew`].
    fn check_not_newer(&self, conn: &Connection) -> Result<u32, Error> {
        let found = Self::schema_version(conn)?;
        let supported = self.supported();
        if found > supported {
            return Err(Error::SchemaTooNew { found, supported });
        }
        Ok(found)
    }
}

fn journal_mode(conn: &Connection) -> rusqlite::Result<String> {
    conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))
}

/// Puts the database in WAL mode, or leaves it as it is where SQLite cannot use
/// WAL. It tries until `deadline`: while another connection writes, SQLite
/// refuses the switch at once, whatever the busy timeout.
///
/// It replaces the busy timeout of `conn`.
fn switch_to_wal(conn: &mut Connection, deadline: Instant) -> Result<(), Error> {
    thread_local! {
        // A busy handler is a plain function, so it cannot capture this.
        // SQLite calls it on the thread that runs the statement.
        static DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    DEADLINE.set(Some(deadline));
    // Readers are waited for inside SQLite, which holds new ones off. Its own
    // busy timeout adds up the sleeps it asked for, not the time they took,
    // which is over twice as long where the system delays timers.
    conn.busy_handler(Some(|_| {
        let wait = DEADLINE.get().is_some_and(|at| Instant::now() < at);
        if wait {
            thread::sleep(RETRY);
        }
        wait
    }))?;
    loop {
        let switched = conn
            .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get::<_, String>(0))
            .map_err(Error::from);
        match switched {
            Err(Error::Busy(_)) if Instant::now() < deadline => thread::sleep(RETRY),
            other => return other.map(drop),
        }
    }
}

/// A read-only connection with the busy timeout set and no version check.
fn connect_read_only(path: &Path) -> Result<Connection, Error> {
    // URI as in `Connection::open`, so both read a path the same way.
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_URI;
    let conn = Connection::open_with_flags(path, flags)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    Ok(conn)
}

/// An error from the first query of a read-only connection, said in terms of
/// what the user can change.
fn explain_read_only(path: &Path, error: Error) -> Error {
    match error {
        Error::Sqlite(source) if source.sqlite_error_code() == Some(ErrorCode::ReadOnly) => {
            Error::ReadOnlyDirectory {
                path: path.to_owned(),
                source,
            }
        }
        other => other,
    }
}

/// Runs `f` in an immediate transaction, which takes the write lock before the
/// first statement. It commits when `f` returns `Ok` and rolls back otherwise.
pub fn write<T, E: From<Error>>(
    conn: &mut Connection,
    f: impl FnOnce(&Transaction) -> Result<T, E>,
) -> Result<T, E> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(Error::from)?;
    let out = f(&tx)?;
    tx.commit().map_err(Error::from)?;
    Ok(out)
}
