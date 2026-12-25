//! `sample` keeps short notes. It is a small tool that uses every belay crate;
//! this file is its command line adapter and its server.

mod logic;

use std::convert::Infallible;
use std::io;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use belay_cli::{
    Cli, CliError, Completions, Contract, Input, MIB, Parsed, PositionalText, Shell, TextError,
    args_from_process, env_from_process, run_async, text_name,
};
use belay_core::{
    Categorize, Category, Diagnostics, FormatReport, PathReport, Render, RoleReport, Specs, Style,
    ToolInfo,
};
use belay_discovery::{Claim, ServerStatus};
use belay_skill::Skill;
use clap::{CommandFactory, Parser, Subcommand};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::net::TcpListener;

use logic::{Ctx, PutInput, WaitInput};

pub(crate) const TOOL: ToolInfo = ToolInfo {
    name: "sample",
    env_prefix: "SAMPLE",
    human_role: Some("human"),
    version: env!("CARGO_PKG_VERSION"),
};

/// How long the server waits after a failed `accept`.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

belay_cli::global_args!(TOOL);

// The port `serve` listens on also comes from `SAMPLE_PORT`.
belay_cli::env_flag!(Port, "port", "PORT");

/// The port when neither the flag nor the variable names one.
const DEFAULT_PORT: u16 = 7979;

text_name!(
    Body,
    "body",
    "BODY",
    "The text of the note, or `-` for stdin",
    MIB
);

/// Keep short notes.
#[derive(Parser)]
#[command(name = "sample", version)]
struct Root {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    command: Option<Command>,
}

impl Parsed for Root {
    fn globals(&self) -> belay_cli::Globals {
        self.global.values()
    }
}

#[derive(Subcommand, belay_core::Specs)]
pub(crate) enum Command {
    /// List all notes by name.
    #[belay(reads)]
    List,
    /// Write a note, if it is still at the revision you read.
    #[belay(writes, needs_dir)]
    Put {
        /// The name of the note.
        name: String,
        #[command(flatten)]
        body: PositionalText<Body>,
        /// The revision you read, or 0 for a new note.
        #[arg(long, value_name = "REV")]
        base: u32,
    },
    /// Close a note to further writes.
    #[belay(writes, human_only)]
    Seal {
        /// The name of the note.
        name: String,
    },
    /// Wait until a note moves past a revision.
    #[belay(reads)]
    Wait {
        /// The name of the note.
        name: String,
        /// Wait for a revision above this one; a missing note is at 0.
        #[arg(long, value_name = "REV")]
        after: u32,
        /// Give up after this many seconds.
        #[arg(long, value_name = "SECONDS", default_value_t = 30)]
        timeout: u64,
    },
    /// Serve the database until interrupted.
    #[belay(local, hidden_from_skill)]
    Serve {
        #[arg(long, value_name = "PORT", help = port_help())]
        port: Option<u16>,
    },
    /// Show the address of the running server.
    #[belay(reads)]
    Status,
    /// Print the agent skill, or check an installed copy.
    #[belay(local, needs_dir, hidden_from_skill)]
    Skill {
        /// Compare this file with the skill instead of printing it.
        #[arg(long, value_name = "PATH")]
        check: Option<PathBuf>,
    },
    /// Print the completions of this tool for a shell.
    #[belay(local, hidden_from_skill)]
    Completions {
        /// The shell to complete for.
        #[arg(value_enum)]
        shell: Shell,
    },
    /// Show how this call is set up.
    #[belay(reads, needs_dir)]
    Doctor,
    /// Print the schema of a result or an input, or list the schemas.
    #[belay(local)]
    Schema {
        /// The schema to print; leave it out to list them.
        name: Option<String>,
    },
    /// Print a longer explanation, or list the topics.
    #[belay(local)]
    Docs {
        /// The topic to print; leave it out to list them.
        topic: Option<String>,
    },
}

fn port_help() -> String {
    format!(
        "The port to listen on, on the loopback address; 0 picks a free one. \
         The default is {DEFAULT_PORT} (`{}`)",
        belay_cli::variable::<Port>(&TOOL)
    )
}

/// Where the server can be reached: its fields in discovery, and the result of
/// `status`.
#[derive(Debug, Serialize, Deserialize, belay_core::Report)]
#[report(done)]
struct Address {
    address: String,
}

impl Render for Address {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, _: &Style) -> String {
        self.address.clone()
    }
}

/// What `serve` prints once it is ready.
#[derive(Debug, Serialize, belay_core::Report)]
#[report(done)]
struct Served {
    address: String,
    database: String,
}

impl Render for Served {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, _: &Style) -> String {
        format!("serving {} for {}", self.address, self.database)
    }
}

#[derive(Debug, Error)]
enum MainError {
    #[error(transparent)]
    Logic(#[from] logic::Error),
    #[error(transparent)]
    Cli(#[from] CliError),
    #[error(transparent)]
    Text(#[from] TextError),
    #[error(transparent)]
    Db(#[from] belay_sqlite::Error),
    #[error(transparent)]
    Path(#[from] belay_core::PathError),
    #[error(transparent)]
    Git(#[from] belay_git::Error),
    #[error(transparent)]
    Discovery(#[from] belay_discovery::Error),
    #[error(transparent)]
    Skill(#[from] belay_skill::Error),
    #[error(transparent)]
    Contract(#[from] belay_cli::ContractError),
    #[error("no sample server is running for {}", db.display())]
    NoServer { db: PathBuf },
    /// The runtime, listener or signal setup of `serve`.
    #[error("cannot run the server")]
    Server(#[source] io::Error),
    /// A flag's environment variable holds a value that cannot be used.
    #[error(transparent)]
    Flag(#[from] belay_cli::FlagError),
}

impl Categorize for MainError {
    fn category(&self) -> Category {
        match self {
            Self::Logic(error) => error.category(),
            Self::Cli(error) => error.category(),
            Self::Text(error) => error.category(),
            Self::Db(error) => error.category(),
            Self::Path(error) => error.category(),
            Self::Git(error) => error.category(),
            Self::Discovery(error) => error.category(),
            Self::Skill(error) => error.category(),
            Self::Contract(error) => error.category(),
            Self::NoServer { .. } => Category::NotFound,
            Self::Server(_) => Category::Storage,
            Self::Flag(error) => error.category(),
        }
    }
}

fn main() -> ExitCode {
    let (cli, root) = match Cli::parse::<Root>(&TOOL, args_from_process(), env_from_process()) {
        Ok(parsed) => parsed,
        Err(status) => return status,
    };
    let Some(command) = root.command else {
        return cli.help_as_usage(Root::command());
    };
    match command {
        Command::List => {
            // `list` does not use the caller's directory, so a removed one does
            // not fail it.
            let result = context(&cli, PathBuf::new()).and_then(|ctx| Ok(logic::list(&ctx)?));
            cli.finish(result)
        }
        Command::Put { name, body, base } => {
            let result = put(&cli, name, body, base);
            cli.finish(result)
        }
        Command::Seal { name } => {
            // No directory is needed here either.
            let result =
                context(&cli, PathBuf::new()).and_then(|ctx| Ok(logic::seal(&ctx, &name)?));
            cli.finish(result)
        }
        Command::Wait {
            name,
            after,
            timeout,
        } => {
            let input = WaitInput {
                name,
                after,
                timeout: Duration::from_secs(timeout),
            };
            // A bar on a terminal; nothing for an agent, a pipe or JSON.
            let progress = cli.progress();
            // No directory is needed here either.
            let result = context(&cli, PathBuf::new())
                .and_then(|ctx| Ok(run_async(logic::wait(&ctx, input, &progress))??));
            cli.finish(result)
        }
        Command::Serve { port } => {
            match serve_port(&cli, port).and_then(|port| serve(&cli, port)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => cli.finish(Err::<Served, _>(error)),
            }
        }
        Command::Status => {
            let result = status(&cli);
            cli.finish(result)
        }
        Command::Skill { check: None } => cli.finish(skill().generate().map_err(MainError::from)),
        Command::Skill { check: Some(path) } => {
            cli.finish(skill().check(&path).map_err(MainError::from))
        }
        Command::Completions { shell } => cli.finish(Ok::<_, MainError>(Completions::new(
            Root::command(),
            shell,
            TOOL.name,
        ))),
        Command::Doctor => {
            let result = doctor(&cli);
            cli.finish(result)
        }
        Command::Schema { name } => cli.finish(
            contract()
                .schema_reply(name.as_deref())
                .map_err(MainError::from),
        ),
        Command::Docs { topic } => cli.finish(
            contract()
                .docs_reply(topic.as_deref())
                .map_err(MainError::from),
        ),
    }
}

/// A schema that is not JSON, written to `schema note-types` unchanged.
const NOTE_TYPES: &str = "\
export interface Note {
  name: string;
  body: string;
  revision: number;
}
";

/// The schemas and doc topics that `schema` and `docs` answer from. The schemas
/// are derived from the types the commands print, so they cannot drift.
fn contract() -> Contract {
    let schema =
        |value: schemars::Schema| serde_json::to_value(value).expect("a schema serializes to JSON");
    Contract::new()
        .schema(
            "note",
            "A note, as `put` prints it",
            schema(schemars::schema_for!(logic::Note)),
        )
        .schema(
            "notes",
            "The notes, as `list` prints them",
            schema(schemars::schema_for!(logic::Notes)),
        )
        .schema_text(
            "note-types",
            "TypeScript declarations of a note",
            NOTE_TYPES,
        )
        .doc(
            "revisions",
            "How --base and revisions decide a write",
            include_str!("../skill/revisions.md"),
        )
}

/// The database of this call. Only a command that uses it asks, so the others
/// work where it cannot be located.
fn database(cli: &Cli) -> Result<PathBuf, MainError> {
    let flag = cli.globals().db.as_deref();
    Ok(belay_sqlite::resolve_path(&TOOL, flag, cli.env())?)
}

fn context(cli: &Cli, cwd: PathBuf) -> Result<Ctx, MainError> {
    let caller = cli
        .caller()
        .expect("sample names a human role, so every call has a caller")
        .clone();
    Ok(Ctx {
        caller,
        cwd,
        db: database(cli)?,
    })
}

fn put(
    cli: &Cli,
    name: String,
    body: PositionalText<Body>,
    base: u32,
) -> Result<logic::Note, MainError> {
    let body = body.resolve(&mut Input::stdin())?;
    let ctx = context(cli, cli.cwd()?)?;
    Ok(logic::put(&ctx, PutInput { name, body, base })?)
}

/// The port `serve` listens on: the flag, else SAMPLE_PORT, else the default
/// that help states.
fn serve_port(cli: &Cli, flag: Option<u16>) -> Result<u16, MainError> {
    Ok(belay_cli::stated::<Port, u16>(flag, &TOOL, cli.env())?.unwrap_or(DEFAULT_PORT))
}

/// Serves until SIGINT or SIGTERM. The server accepts connections and closes
/// them; it exists to be discovered.
fn serve(cli: &Cli, port: u16) -> Result<(), MainError> {
    let db = database(cli)?;
    // Creates the database and its directory, which the claim needs.
    logic::DB.open(&db)?;
    let claim = Claim::acquire(&db)?;
    // Declared before the runtime, so it drops after it: the socket and the
    // lock go only when the listener has stopped.
    let mut bound = None;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(MainError::Server)?;
    runtime.block_on(async {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(MainError::Server)?;
        let address = listener
            .local_addr()
            .map_err(MainError::Server)?
            .to_string();
        let status = ServerStatus::current(
            TOOL.version,
            Address {
                address: address.clone(),
            },
        );
        let answerer = bound.insert(claim.bind()?).answerer(&status)?;
        // Registered before the result tells a caller that it may send one.
        let stop = belay_cli::shutdown_signal()?;
        cli.emit(&Served {
            address,
            database: db.to_string_lossy().into_owned(),
        })?;
        // Awaited here and not spawned, so that a listener or answerer that
        // fails or panics ends the server rather than leaving it deaf.
        tokio::select! {
            () = stop => Ok(()),
            never = accept(listener) => match never {},
            Err(error) = answerer.run() => Err(error.into()),
        }
    })
}

/// Closes each connection at once.
async fn accept(listener: TcpListener) -> Infallible {
    loop {
        // Accept fails transiently (out of descriptors); do not spin.
        if listener.accept().await.is_err() {
            tokio::time::sleep(ACCEPT_RETRY).await;
        }
    }
}

fn status(cli: &Cli) -> Result<Address, MainError> {
    let db = database(cli)?;
    match belay_discovery::query::<Address>(&db)? {
        Some(status) => Ok(status.app),
        None => Err(MainError::NoServer { db }),
    }
}

/// Reads only: it neither creates nor migrates the database.
fn doctor(cli: &Cli) -> Result<Diagnostics, MainError> {
    let ctx = context(cli, cli.cwd()?)?;
    let (format, reason) = cli.format();
    // A git that cannot run or refuses the directory is what doctor exists to
    // find, so it is a problem in the report and not an error that ends the command.
    let mut problems = Vec::new();
    let scope = match belay_git::detect(&ctx.cwd) {
        Ok(scope) => Some(scope.report()),
        Err(error @ (belay_git::Error::Run { .. } | belay_git::Error::Git { .. })) => {
            problems.push(error.to_string());
            None
        }
        Err(error) => return Err(error.into()),
    };
    Ok(Diagnostics {
        role: Some(RoleReport {
            role: ctx.caller.role_label,
            reason: ctx.caller.role_reason,
        }),
        format: Some(FormatReport { format, reason }),
        database: Some(logic::DB.report(&ctx.db)),
        config: Some(PathReport::new(&belay_core::config_path(
            &TOOL,
            None,
            cli.env(),
        )?)),
        cache: Some(PathReport::new(&belay_core::cache_dir(&TOOL, cli.env())?)),
        scope,
        server: Some(belay_discovery::report::<Address>(&ctx.db, |app| {
            app.address.clone()
        })),
        problems,
        ..Diagnostics::default()
    })
}

/// The agent skill of this tool.
pub(crate) fn skill() -> Skill<'static> {
    Skill {
        tool: &TOOL,
        description: "Keep short notes with sample. A test tool for belay.",
        template: include_str!("../skill/template.md"),
        slots: &[("purpose", include_str!("../skill/purpose.md"))],
        command: Root::command(),
        specs: Command::specs(),
        // The usual advice for 3 says to start a server, which is a command this
        // skill hides.
        advice: &[(
            3,
            "Check the name with `sample list`. If `status` found no server, carry on: \
             no other command needs one.",
        )],
    }
}
