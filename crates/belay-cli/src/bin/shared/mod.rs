//! The commands of the two test tools, which the integration tests run.

use std::future::pending;
use std::process::ExitCode;

use belay_cli::{
    Cli, CliError, Input, MIB, OptionalPositionalText, Parsed, PositionalText, TextArg,
    TitlePositional, args_from_process, env_from_process, run_async, text_name,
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
    /// Writes an optional text that follows an identifier
    Amend {
        id: String,
        #[command(flatten)]
        body: OptionalPositionalText<Body>,
        #[arg(long, allow_hyphen_values = true)]
        tag: Option<String>,
    },
    /// Writes a text that a flag gives for an identifier
    Describe {
        id: String,
        #[command(flatten)]
        body: TextArg<Body>,
    },
    /// Writes a title
    Heading {
        #[command(flatten)]
        title: TitlePositional<Body>,
    },
    /// Takes positionals of the tool's own, with ids like those belay once
    /// used for its texts
    Own {
        run_inline: std::path::PathBuf,
        #[arg(allow_hyphen_values = true)]
        note_inline: String,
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
    /// Reports many steps at once, then stays on the last one for a while
    Stall,
    /// Draws a bar, waits for a line on standard input, then logs
    LogOnceTold,
    /// Blocks inside a poll until a line arrives, which is its last poll
    BlockInPoll,
    /// Waits until it is interrupted, over blocking work that reads a line
    HangOverBlockingWork,
    /// Raises SIGINT once its work has finished, with a bar on screen and
    /// blocking work left
    InterruptAfterWork,
    /// Waits in two runs at once, one of which is slow to drop
    HangTwice,
    /// Runs a command that waits, then serves until a stop signal, and then
    /// takes until a line arrives to shut down
    Serve {
        /// Gives the shutdown future up without waiting on it
        #[arg(long)]
        give_up: bool,
        /// Serves while a command that waits runs on another thread
        #[arg(long, conflicts_with = "give_up")]
        beside_a_run: bool,
        /// Waits until it is interrupted once the server has shut down
        #[arg(long)]
        then_hang: bool,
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
        Command::Amend { id, body, .. } => {
            let text = body.resolve(&mut Input::stdin());
            cli.finish(text.map(|body| Json((id, body))))
        }
        Command::Describe { id, body } => {
            let text = body.resolve(&mut Input::stdin());
            cli.finish(text.map(|body| Json((id, body))))
        }
        Command::Heading { title } => {
            let text = title.resolve(&mut Input::stdin());
            cli.finish(text.map(Json))
        }
        Command::Own {
            run_inline,
            note_inline,
        } => done(cli, Json((run_inline, note_inline))),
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
        Command::Stall => {
            let progress = cli.progress();
            for step in 0..500 {
                progress.report(step, Some(501), "small file");
            }
            progress.report(500, Some(501), "the last file");
            std::thread::sleep(std::time::Duration::from_secs(1));
            drop(progress);
            done(cli, Raw(b"done\n".to_vec()))
        }
        Command::LogOnceTold => {
            cli.init_logging();
            let progress = cli.progress();
            progress.report(1, Some(3), "step one");
            if let Err(error) = cli.emit(&Raw(b"ready\n".to_vec())) {
                return cli.finish(Err::<Raw, _>(error));
            }
            let told = std::io::stdin().read_line(&mut String::new());
            tracing::info!("a log line");
            progress.report(2, Some(3), "step two");
            drop(progress);
            done(cli, Raw(format!("told: {}\n", told.is_ok()).into_bytes()))
        }
        Command::BlockInPoll => {
            let waited = run_async(async {
                cli.emit(&Raw(b"ready\n".to_vec()))?;
                read_line();
                Ok::<_, CliError>(Raw(b"result\n".to_vec()))
            });
            cli.finish(waited.and_then(|result| result))
        }
        Command::HangOverBlockingWork => {
            let waited = run_async(async {
                tokio::task::spawn_blocking(read_line);
                cli.emit(&Raw(b"ready\n".to_vec()))?;
                let _guard = Dropped;
                pending::<Result<Raw, CliError>>().await
            });
            cli.finish(waited.and_then(|result| result))
        }
        Command::InterruptAfterWork => {
            let progress = cli.progress();
            progress.report(2, Some(3), "step two");
            let waited = run_async(async {
                let (shutting_down, shut_down) = std::sync::mpsc::channel::<()>();
                // Dropped with the runtime, after the work has finished.
                tokio::spawn(async move {
                    let _shutting_down = shutting_down;
                    pending::<()>().await
                });
                tokio::task::spawn_blocking(move || {
                    // Ends when the sender is dropped.
                    let _ = shut_down.recv();
                    let _ = signal_hook::low_level::raise(signal_hook::consts::SIGINT);
                    std::thread::sleep(std::time::Duration::from_secs(30));
                });
                // Both tasks start before this returns.
                tokio::task::yield_now().await;
            });
            done(
                cli,
                Raw(format!("returned: {}\n", waited.is_ok()).into_bytes()),
            )
        }
        Command::HangTwice => {
            std::thread::spawn(|| {
                let _ = run_async(async {
                    let _guard = SlowlyDropped;
                    say("ready");
                    pending::<()>().await
                });
            });
            let waited = run_async(async {
                let _guard = Dropped;
                say("ready");
                pending::<Result<Raw, CliError>>().await
            });
            cli.finish(waited.and_then(|result| result))
        }
        Command::Serve {
            give_up,
            beside_a_run,
            then_hang,
        } => {
            let mut served = run_async(async {}).and_then(|()| {
                if beside_a_run {
                    start_a_run();
                }
                serve(give_up)
            });
            if then_hang {
                served = served.and_then(|()| {
                    run_async(async {
                        say("hanging");
                        pending::<()>().await
                    })
                });
            }
            cli.finish(served.map(|()| Raw(Vec::new())))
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

/// Starts a command that waits for ever on a thread of its own, and returns
/// once it is waiting.
fn start_a_run() {
    let (started, waiting) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = run_async(async {
            let _ = started.send(());
            pending::<()>().await
        });
    });
    let _ = waiting.recv();
}

/// Serves until a stop signal, then takes until a line arrives to shut down.
fn serve(give_up: bool) -> Result<(), CliError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(CliError::Runtime)?;
    runtime.block_on(async {
        let stop = belay_cli::shutdown_signal()?;
        if give_up {
            drop(stop);
        } else {
            say("ready");
            stop.await;
        }
        say("stopped");
        read_line();
        Ok(())
    })
}

/// Writes a line for the test to wait for.
fn say(line: &str) {
    use std::io::Write as _;
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{line}").and_then(|()| stdout.flush());
}

/// Blocks until the test writes a line.
fn read_line() {
    let _ = std::io::stdin().read_line(&mut String::new());
}

/// Says on standard error that it was dropped, after taking a while.
struct SlowlyDropped;

impl Drop for SlowlyDropped {
    fn drop(&mut self) {
        std::thread::sleep(std::time::Duration::from_millis(300));
        eprintln!("slowly dropped");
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
