//! The commands of the two test tools, which the integration tests run.

use std::future::pending;
use std::process::ExitCode;

use belay_cli::{
    Cli, CliError, Input, MIB, Parsed, PositionalText, args_from_process, env_from_process,
    run_async, text_name,
};
use belay_core::{
    Categorize, Category, Progress as _, Render, Report, Status, Style, ToolInfo, Warning,
};
use clap::{Subcommand, ValueEnum};
use serde::Serialize;
use thiserror::Error;

text_name!(Body, "body", "BODY", "Body text", MIB);

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Ends with a result
    Ok {
        #[arg(long, value_enum, default_value_t = Outcome::Done)]
        outcome: Outcome,
        #[arg(long, value_name = "TEXT")]
        warn: Vec<String>,
    },
    /// Writes bytes that are not text
    Raw,
    /// Writes a large result
    Big,
    /// Writes a large result after a wait that has finished
    BigAfterWait,
    /// Fails with an error of one category
    Fail {
        #[arg(value_parser = category)]
        category: Category,
    },
    /// Shows who is calling
    Caller,
    /// Shows who is calling, with the role forced to human
    CallerAsHuman,
    /// Shows the current directory
    Cwd,
    /// Writes the database variable as bytes
    EnvDb,
    /// Shows the database flag
    GlobalDb,
    /// A group whose subcommand is required
    #[command(subcommand)]
    Group(Group),
    /// Writes a text that follows an identifier
    Note {
        id: String,
        #[command(flatten)]
        body: PositionalText<Body>,
    },
    /// Reports progress, then ends with a result
    Progress {
        /// Writes a log line and a warning in the middle of the run
        #[arg(long)]
        noise: bool,
        /// Raises SIGINT while the progress is shown
        #[arg(long)]
        interrupt: bool,
    },
    /// Waits until it is interrupted
    Hang {
        /// Completes another wait first
        #[arg(long)]
        after_a_run: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum Group {
    Item,
}

#[derive(ValueEnum, Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Done,
    TimedOut,
    Findings,
}

fn category(code: &str) -> Result<Category, String> {
    [
        Category::Failure,
        Category::Usage,
        Category::NotFound,
        Category::Invalid,
        Category::Refused,
        Category::Conflict,
        Category::Storage,
        Category::Busy,
        Category::Unavailable,
    ]
    .into_iter()
    .find(|category| category.code() == code)
    .ok_or_else(|| "not a category code".to_owned())
}

#[derive(Serialize)]
struct Outcomes {
    outcome: Outcome,
    #[serde(skip)]
    warnings: Vec<Warning>,
}

impl Report for Outcomes {
    fn status(&self) -> Status {
        match self.outcome {
            Outcome::Done => Status::Done,
            Outcome::TimedOut => Status::TimedOut,
            Outcome::Findings => Status::Findings,
        }
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
}

impl Render for Outcomes {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, _: &Style) -> String {
        let value = self.outcome.to_possible_value();
        let name = value.as_ref().map_or("", |value| value.get_name());
        format!("outcome: {name}")
    }
}

/// Bytes written as they are.
#[derive(Report)]
#[report(done)]
struct Raw(Vec<u8>);

impl Render for Raw {
    fn json(&self) -> serde_json::Result<String> {
        Ok(String::new())
    }

    fn text(&self, _: &Style) -> String {
        String::new()
    }

    fn raw(&self) -> Option<&[u8]> {
        Some(&self.0)
    }
}

#[derive(Report, Serialize)]
#[report(done)]
struct Big {
    text: String,
}

impl Render for Big {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, _: &Style) -> String {
        self.text.clone()
    }
}

/// A value whose text form is its JSON.
#[derive(Report)]
#[report(done)]
struct Json<T>(T);

impl<T: Serialize> Render for Json<T> {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(&self.0)
    }

    fn text(&self, _: &Style) -> String {
        serde_json::to_string(&self.0).expect("the test values serialize")
    }
}

#[derive(Serialize)]
struct Directory {
    cwd: String,
}

#[derive(Serialize)]
struct Database {
    db: Option<String>,
}

#[derive(Debug, Error)]
#[error("failed")]
struct Failed(Category);

impl Categorize for Failed {
    fn category(&self) -> Category {
        self.0
    }
}

/// Says on standard error that it was dropped.
struct Dropped;

impl Drop for Dropped {
    fn drop(&mut self) {
        eprintln!("dropped");
    }
}

/// The whole of a test tool after its `main` has cleared the empty variables.
/// `command` takes the subcommand out of the root command `A`.
pub fn run<A: Parsed>(tool: &'static ToolInfo, command: fn(A) -> Option<Command>) -> ExitCode {
    let (cli, root) = match Cli::parse::<A>(tool, args_from_process(), env_from_process()) {
        Ok(parsed) => parsed,
        Err(status) => return status,
    };
    match command(root) {
        Some(command) => dispatch(cli, command),
        None => cli.help_as_usage(A::command()),
    }
}

fn dispatch(cli: Cli, command: Command) -> ExitCode {
    match command {
        Command::Ok { outcome, warn } => {
            let warnings = warn.into_iter().map(Warning).collect();
            done(cli, Outcomes { outcome, warnings })
        }
        Command::Group(Group::Item) => done(
            cli,
            Outcomes {
                outcome: Outcome::Done,
                warnings: Vec::new(),
            },
        ),
        Command::Note { id, body } => {
            let mut input = Input::stdin();
            let text = body.resolve(&mut input);
            cli.finish(text.map(|body| Json((id, body))))
        }
        Command::Raw => done(cli, Raw(b"raw\x00\xff".to_vec())),
        Command::Big => done(cli, big()),
        Command::BigAfterWait => {
            let waited = run_async(async {});
            cli.finish(waited.map(|()| big()))
        }
        Command::Fail { category } => cli.finish(Err::<Raw, _>(Failed(category))),
        Command::Caller => {
            let caller = cli.caller().cloned();
            done(cli, Json(caller))
        }
        Command::CallerAsHuman => {
            let caller = cli.caller_with_role(belay_core::Role::Human);
            done(cli, Json(caller))
        }
        Command::Cwd => {
            let directory = cli.cwd().map(|cwd| {
                Json(Directory {
                    cwd: cwd.to_string_lossy().into_owned(),
                })
            });
            cli.finish(directory)
        }
        Command::EnvDb => {
            let variable = format!("{}_DB", cli.tool().env_prefix);
            let value = cli.env().get_os(&variable);
            let bytes = value.map_or(Vec::new(), |value| value.as_encoded_bytes().to_vec());
            done(cli, Raw(bytes))
        }
        Command::GlobalDb => {
            let db = cli.globals().db.as_ref();
            let db = db.map(|db| db.to_string_lossy().into_owned());
            done(cli, Json(Database { db }))
        }
        Command::Progress { noise, interrupt } => {
            let progress = cli.progress();
            progress.report(1, Some(3), "step one");
            if noise {
                cli.init_logging();
                tracing::warn!("a log line");
                cli.warn(&Warning("a warning".to_owned()));
            }
            progress.report(2, Some(3), "step two");
            if interrupt {
                let waited = run_async(async {
                    let _ = signal_hook::low_level::raise(signal_hook::consts::SIGINT);
                    pending::<Result<Raw, CliError>>().await
                });
                return cli.finish(waited.and_then(|result| result));
            }
            done(
                cli,
                Outcomes {
                    outcome: Outcome::Done,
                    warnings: vec![Warning("a result warning".to_owned())],
                },
            )
        }
        Command::Hang { after_a_run } => {
            if after_a_run && let Err(error) = run_async(async {}) {
                return cli.finish(Err::<Raw, _>(error));
            }
            let waited = run_async(async {
                // Printed from inside, so SIGINT is already handled when the
                // test reads it.
                cli.emit(&Raw(b"ready\n".to_vec()))?;
                let _guard = Dropped;
                pending::<Result<Raw, CliError>>().await
            });
            cli.finish(waited.and_then(|result| result))
        }
    }
}

/// A result larger than a pipe holds.
fn big() -> Big {
    Big {
        text: "x".repeat(1 << 20),
    }
}

/// Finishes a command that cannot fail.
fn done<T: Render>(cli: Cli, value: T) -> ExitCode {
    cli.finish(Ok::<T, CliError>(value))
}
