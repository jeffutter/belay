# Adopting belay

How to build a tool on belay. The snippets build one tool, `mytool`, step by step: each adds to the files of the steps before it. [The contract](contract.md) says how the result behaves. [`examples/sample`](../examples/sample/src/main.rs) is a complete tool that does everything below.

## 1. Add the crates

Take the crates you need from one tag, the same for all of them:

<!-- unreleased -->
> [!WARNING]
> Until the release after v0.2.0, the snippets on this page need the current source. They do not compile against v0.2.0, the tag they name: `global_args!` and other calls have changed since. To follow this page, write `rev = "<commit>"` in place of `tag = "v0.2.0"`, and end the flake URL with the same commit, one of `main` that holds this text. When you move a tool from v0.2.0, see [Upgrading from v0.2.0](#upgrading-from-v020). To stay on v0.2.0, [read this page at that tag](https://github.com/jeffutter/belay/blob/v0.2.0/docs/adopting.md).
<!-- end unreleased -->

```toml
[dependencies]
belay-cli = { git = "https://github.com/jeffutter/belay", tag = "v0.2.0" }
belay-core = { git = "https://github.com/jeffutter/belay", tag = "v0.2.0" }
belay-skill = { git = "https://github.com/jeffutter/belay", tag = "v0.2.0" }
clap = { version = "4.6", features = ["derive"] }
serde_json = "1"
thiserror = "2"
tokio = { version = "1", features = ["time"] }

[dev-dependencies]
belay-test = { git = "https://github.com/jeffutter/belay", tag = "v0.2.0" }
tempfile = "3"
```

The tags on this page name the latest release, but the page describes the library in the source tree that holds it, which can be ahead of that release. If something described here is missing from the tag, read this page as it is at the tag.

Add `belay-sqlite`, `belay-git` and `belay-discovery` the same way when the tool needs them. `belay-sqlite` re-exports `rusqlite`. The derives of `belay-macros` come through `belay-core`. belay declares Rust 1.89 as its minimum version and is written for Linux and macOS.

## 2. Write `main` in order

1. `Cli::parse` with `args_from_process()` and `env_from_process()`. On `Err`, return that status.
2. Run the command, inside `run_async` if it waits.
3. Return `cli.finish` of its result.

`src/main.rs`:

```rust
use std::process::ExitCode;

use belay_cli::{Cli, Parsed, args_from_process, env_from_process};
use belay_core::{Render, Report, Status, Style, ToolInfo, Warning};
use clap::{CommandFactory, Parser, Subcommand};

const TOOL: ToolInfo = ToolInfo {
    name: "mytool",
    env_prefix: "MYTOOL",
    human_role: Some("human"),
    version: env!("CARGO_PKG_VERSION"),
};

// The shared flags follow the prefix and the human name of `TOOL`.
belay_cli::global_args!(TOOL);

/// Say hello.
#[derive(Parser)]
#[command(name = "mytool", version)]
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
enum Command {
    /// Greet someone.
    #[belay(reads)]
    Greet { name: String },
}

struct Greeting(String);

impl Report for Greeting {
    fn status(&self) -> Status {
        Status::Done
    }

    fn warnings(&self) -> &[Warning] {
        &[]
    }
}

impl Render for Greeting {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(&self.0)
    }

    fn text(&self, _: &Style) -> String {
        self.0.clone()
    }
}

fn main() -> ExitCode {
    let (cli, root) = match Cli::parse::<Root>(&TOOL, args_from_process(), env_from_process()) {
        Ok(parsed) => parsed,
        Err(status) => return status,
    };
    match root.command {
        None => cli.help_as_usage(Root::command()),
        Some(Command::Greet { name }) => {
            let result: Result<_, belay_cli::CliError> = Ok(Greeting(format!("hello {name}")));
            cli.finish(result)
        }
    }
}
```

Set `human_role` to `None` for a tool that does not tell its callers apart. It then has no `--role`, `--author` or `--session`.

`Cli` gives the command what the process knows. Pass these facts into the logic:

* `cli.caller()`: role, author and session. `cli.caller_with_role(role)` is for a command that always runs as one role.
* `cli.globals()`: the shared flags, such as `--db`.
* `cli.env()`: the environment, as an `Env`.
* `cli.format()` and `cli.style()`: the output format and whether to color text. Code that renders without a `Cli`, such as a server's terminal interface, calls `belay_core::Style::from_env(env)` instead of repeating the rule.
* `cli.cwd()`: the working directory.

`Cli` also writes for the command:

* `cli.emit` writes a result before the command ends, as a server does when it is ready.
* `cli.warn` writes a warning before a failure.
* `cli.init_logging()` sends `tracing` events to standard error, at the level in `<PREFIX>_LOG` (see "Logging" in the contract). Use `tracing::info!` and its siblings for lines that are neither a result nor a warning, such as a server's start-up and per-request lines. They do not tear a progress bar. The tool then needs `tracing = "0.1"` in its dependencies.

A command that waits runs inside `run_async`, which ends the process on SIGINT (step 5). Do not block inside the future: SIGINT is seen only when it next waits. A server builds its own runtime instead and stops on `belay_cli::shutdown_signal()`, which completes on SIGINT or SIGTERM. Call it before the result that says the server is ready, as `serve` in the sample does. See "Signals" in the contract.

A command that writes files for the caller, such as `get --out`, uses `belay_cli::write_tree(dir, files)`. It checks every path and everything already on disk before it writes anything, and refuses two files under one name, also a name the file system takes for another by its case or Unicode form. It never follows a symlink below `dir`, and replaces each file atomically, keeping the permission bits of the old one. A refusal is `Category::Refused` and a failed write is `Category::Storage`. `TreeError` maps each to its `Category`, so wrap it in the tool's error type.

## 3. Keep the logic separate and record each command

Put command logic in its own module. It takes typed input and returns typed output, and does not parse arguments, print, exit, or read standard input, the environment or the working directory. Its error type implements `Categorize`, which picks the error code and exit status. An error's own text should not repeat its source, because belay appends the causes. See the sample's [`logic.rs`](../examples/sample/src/logic.rs).

`src/logic.rs`:

```rust
use belay_core::{Categorize, Category};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the name is empty")]
    EmptyName,
}

impl Categorize for Error {
    fn category(&self) -> Category {
        match self {
            Self::EmptyName => Category::Invalid,
        }
    }
}

pub fn greet(name: &str) -> Result<String, Error> {
    if name.is_empty() {
        return Err(Error::EmptyName);
    }
    Ok(format!("hello {name}"))
}
```

`main.rs` gets an error type of its own, which gathers the errors of the logic and of belay:

```rust
mod logic;

use belay_core::{Categorize, Category};

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error(transparent)]
    Logic(#[from] logic::Error),
}

impl Categorize for Error {
    fn category(&self) -> Category {
        match self {
            Self::Logic(error) => error.category(),
        }
    }
}
```

Replace the `Greet` arm of `main`:

```rust
Some(Command::Greet { name }) => {
    let result = logic::greet(&name).map(Greeting).map_err(Error::from);
    cli.finish(result)
}
```

Each later step that names a new error adds it to `Error` in the same way as `Logic`: a variant with `#[error(transparent)]` and `#[from]`, and an arm in `category`.

Derive `Specs` on the command enum. Each command gets a record:

| Variant | `#[belay(...)]` |
|---|---|
| A command without subcommands | Required, with exactly one of `reads`, `writes`, `local` |
| A group: `#[command(subcommand)]` on a newtype variant, or on its only named field when that is not an `Option` | None, or `hidden_from_skill` |
| A variant with an `Option` subcommand field | Required, with exactly one of `reads`, `writes`, `local` |

`local` is for a command that runs as a process on the caller's machine, such as a server or skill output. The optional keys:

* `human_only` or `agent_only`: only that role may run the command. The skill says so.
* `hidden_from_skill`: the skill does not list the command.
* `needs_dir`: the command uses the caller's directory.
* `mcp`: a later adapter may offer the command over MCP.

The last two are only recorded; belay does not act on them.

The derive rejects a required subcommand field next to other fields, `rename_all`, flattened, external and skipped subcommands, aliases, `id`, and the `#[clap]` and `#[structopt]` spellings. It sees only the enum, so it misses a subcommand declared inside the `Args` struct of a newtype variant, and builder settings that change whether a command runs by itself. Compare the records with the `clap` command tree in a test if you use either.

A record only describes the rule. The logic must refuse the wrong role itself.

`Category`, `Status`, `FormatReason`, `RoleReason`, `TextCause` and every error enum of belay (`PathError`, `ResolveError`, `CliError`, `ContractError`, `FlagCause`, `TreeError` and each `Error`) are `#[non_exhaustive]`, so that new variants do not break a tool: a `match` on one needs a wildcard arm. `Format`, `ServerReport`, `Role`, `RolesAllowed`, `Scope`, `SkillState`, `Source` and `ContractReply` are closed sets that a tool can match exhaustively.

## 4. Take long text through the text types

Declare each long field once, then flatten the type that matches its forms. In `main.rs`:

```rust
use belay_cli::{Input, MIB, PositionalText, text_name};
use belay_core::RawText;

text_name!(Body, "body", "BODY", "The text, or `-` for stdin", MIB);

fn submit(body: PositionalText<Body>) -> Result<RawText, Error> {
    let text = body.resolve(&mut Input::stdin())?;
    Ok(RawText::line(&format!("{} bytes", text.len())))
}
```

Add the command to `Command` and its arm to the `match` in `main`, and add `Text` to `Error` for `belay_cli::TextError`. Later steps show a new variant and arm the same way:

```rust
/// Take a text.
#[belay(writes)]
Submit {
    #[command(flatten)]
    body: PositionalText<Body>,
},
```

```rust
Some(Command::Submit { body }) => {
    let result = submit(body);
    cli.finish(result)
}
```

`RawText` is a result of plain text, written unchanged in both formats. The types are:

| Type | Forms | Gives |
|---|---|---|
| `TextArg` | `--<name>`, `--<name>-file` | `Option<String>` |
| `PositionalText` | positional, `--<name>-file` | `String` |
| `OptionalPositionalText` | positional, `--<name>-file` | `Option<String>` |
| `RepeatedText` | `--<name>`, `--<name>-file`, repeatable | `Vec<String>` |
| `TitlePositional` | positional | `String` |
| `TitleFlag` | `--<name>` | `Option<String>` |
| `ByteSource` | `PATH` positional | `Source::Stdin(bytes)` or `Source::Path(path)` |

`PositionalText` and `OptionalPositionalText` must be the last positional of their command, so a command has at most one of them. `--<name>-file` does not fill the positional's place. If another positional came after the text, its usage line would offer `--body-file f extra`, but `extra` would go to the text and the call would fail as a conflict. `Cli::parse` also refuses a positional text that looks like a long flag (see "Text input" in the contract). The types alone do not, so parse through `Cli::parse`.

A text name must not be the name of a shared flag. When a command has several of these, create one `Input` and pass it to each `resolve`, so that a second read of standard input is refused.

`ByteSource` takes no `text_name!`. Its argument is always `PATH`, which is required also in an `Option<ByteSource>`, and its `resolve` takes the size limit. Its help describes a file, a directory of them, or standard input. When your argument is something else, write your own sentence with `source_help!` and name it on the field, as in `ByteSource<ImportPath>`. `is_stdin` says whether the caller named `-`, and `path` gives the path as written; neither reads nor opens anything. Use them when a `-` needs a companion flag, so that a wrong call is refused instead of draining the caller's pipe.

`resolve` fails with a `TextError`. Its `field` is the argument (`TextName::NAME`, or `path` for a `ByteSource`) and its `cause`, a `TextCause`, says what went wrong. belay appends the cause to the field, so the tool needs no wrapper to print `body: the input is empty`.

## 5. Return results that report and render

`Report` and `Render` cover a result. `Report` gives its status (`Done`, `Findings` or `TimedOut`) and its warnings. For a result that is always done and has no warnings, derive it. `Render` gives the JSON form and the text form:

```rust
#[derive(belay_core::Report)]
#[report(done)]
struct Saved {
    bytes: usize,
}

impl Render for Saved {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(&serde_json::json!({ "bytes": self.bytes }))
    }

    fn text(&self, _: &Style) -> String {
        format!("saved {} bytes", self.bytes)
    }
}
```

In `submit`, return `Saved` instead of the `RawText`. `wait`, below, uses the `RawText` import again; until then clippy reports it as unused.

```rust
fn submit(body: PositionalText<Body>) -> Result<Saved, Error> {
    let text = body.resolve(&mut Input::stdin())?;
    Ok(Saved { bytes: text.len() })
}
```

`Render` also has `raw`, which defaults to `None`. Override it to return bytes that replace both formats. A few results are ready made:

* `RawText` ends with the status you choose: `RawText::line(text)`, `RawText::line_findings(text)` (exit 1), `RawText::done(bytes)`, `RawText::findings(bytes)`, and `RawText::empty()` for a command that prints nothing.
* `Reply` holds any `Render` value (`Reply::new(result)`) and delegates to it. A command with several result types returns one, since Rust doesn't let a tool write `Render` for `Box<dyn Render>`.
* `Diagnostics` in `belay-core` is the result of a `doctor` command. A broken setup goes into `Diagnostics::problems`, one line of text each. The result then is `Findings`, exit 1, and the problems show in the JSON `problems` array and as `problem:` lines in text. A part such as `database` that reports a problem does not count by itself; the tool decides. `config`, `cache` and `problems` are among the reserved keys, so they cannot be `tool_fields` keys.

A long-running command can report to a `Progress`: the logic takes `&dyn Progress` and calls `report(done, total, message)`, and the adapter passes `&cli.progress()`. That draws a bar on a terminal and nothing for an agent, a pipe or the JSON format (see "Progress" in the contract).

`run_async` returns the output of the future inside its own `Result`, so a command whose logic can fail unwraps both with `??`. Add to `logic.rs`:

```rust
use std::time::Duration;

use belay_core::Progress;

pub async fn wait(seconds: u64, progress: &dyn Progress) -> Result<u64, Error> {
    for done in 1..=seconds {
        tokio::time::sleep(Duration::from_secs(1)).await;
        progress.report(done, Some(seconds), "waiting");
    }
    Ok(seconds)
}
```

and to `main.rs`, with `Cli` in `Error` for `belay_cli::CliError`:

```rust
use belay_cli::run_async;

fn wait(cli: &Cli, seconds: u64) -> Result<RawText, Error> {
    let progress = cli.progress();
    let waited = run_async(logic::wait(seconds, &progress))??;
    Ok(RawText::line(&format!("waited {waited} s")))
}
```

```rust
/// Wait for a while.
#[belay(reads)]
Wait { seconds: u64 },
```

```rust
Some(Command::Wait { seconds }) => {
    let result = wait(&cli, seconds);
    cli.finish(result)
}
```

## 6. Add the skill, completions and what else the tool needs

### Skill

The skill is built from a template and the command records. The template must use `{{input}}` (how to pass long text) and `{{reference}}` (the commands), and every slot of the tool's own. Show at least one command in it, in a fenced or indented block, for the test in step 10. `src/skill.md`:

````markdown
# mytool

Greet someone:

```sh
mytool greet you
```

## Long text

{{input}}

## Commands

{{reference}}
````

In `main.rs`, with `Skill` in `Error` for `belay_skill::Error`:

```rust
use std::path::PathBuf;

use belay_core::Specs;
use belay_skill::Skill;

pub(crate) fn skill() -> Skill<'static> {
    Skill {
        tool: &TOOL,
        description: "Greet people with mytool.",
        template: include_str!("skill.md"),
        slots: &[],
        command: Root::command(),
        specs: Command::specs(),
        advice: &[],
    }
}
```

```rust
/// Print the agent skill, or check an installed copy.
#[belay(local, hidden_from_skill)]
Skill {
    /// Compare this file with the skill instead of printing it.
    #[arg(long, value_name = "PATH")]
    check: Option<PathBuf>,
},
```

```rust
Some(Command::Skill { check: None }) => {
    let result = skill().generate().map_err(Error::from);
    cli.finish(result)
}
Some(Command::Skill { check: Some(path) }) => {
    let result = skill().check(&path).map_err(Error::from);
    cli.finish(result)
}
```

`description` is one line that says when an agent should use the skill. `slots` are your own `(name, text)` pairs, and `advice` replaces what the exit table advises for a status, as `(status, text)`.

### Completions

```rust
use belay_cli::{Completions, Shell};
```

```rust
/// Print the completions of this tool for a shell.
#[belay(local, hidden_from_skill)]
Completions {
    #[arg(value_enum)]
    shell: Shell,
},
```

```rust
Some(Command::Completions { shell }) => {
    let script = Completions::new(Root::command(), shell, TOOL.name);
    cli.finish(Ok::<_, Error>(script))
}
```

`mkTool` runs this command at build time (step 8).

### A variable for one of your own flags

`env_flag!` gives a flag of your own the treatment the shared flags get. Declare the flag as an `Option`. In the adapter, `stated` answers with the command line when the flag was given, and reads `<PREFIX>_<NAME>` through `Env` when it was not. An empty variable counts as unset, and one the type refuses is a `usage` error that names the variable. Keep the default on the code side of the call, next to the lookup. Here with `Flag` in `Error` for `belay_cli::FlagError`:

```rust
belay_cli::env_flag!(Port, "port", "PORT");

const DEFAULT_PORT: u16 = 7979;

fn port_help() -> String {
    let variable = belay_cli::variable::<Port>(&TOOL);
    format!("The port to listen on (`{variable}`). The default is {DEFAULT_PORT}")
}

fn serve(cli: &Cli, flag: Option<u16>) -> Result<RawText, Error> {
    let port = belay_cli::stated::<Port, u16>(flag, cli.tool(), cli.env())?;
    // A real server listens here. This one only says where it would.
    let port = port.unwrap_or(DEFAULT_PORT);
    Ok(RawText::line(&format!("port {port}")))
}
```

```rust
/// Listen for clients.
#[belay(local, hidden_from_skill)]
Serve {
    #[arg(long, value_name = "PORT", help = port_help())]
    port: Option<u16>,
},
```

```rust
Some(Command::Serve { port }) => {
    let result = serve(&cli, port);
    cli.finish(result)
}
```

`variable` gives the name that the lookup reads, so the help cannot drift from it. Do not use `clap`'s `env`: it reads the process environment rather than the `Env` belay was given, and it refuses a variable that is set but empty. A `ValueEnum` type has no `FromStr`, so give `stated_with` its parser, with `clap::ValueEnum` in scope. It takes a third type argument, for the parser's error: `stated_with::<Paint, Color, _>(flag, cli.tool(), cli.env(), |text| Color::from_str(text, false))`, where `Paint` is the name `env_flag!` declares for the flag. Both refuse a variable that is not UTF-8, also for a path. To take any path, as `--db` does, read `Env::get_os` with the name from `variable`. Do not use `Env::get` for a value you check, because it reads bytes that are not UTF-8 as unset.

### Database, files, git and server

Add `belay-sqlite`, `belay-git` or `belay-discovery` as in step 1. Their crate documentation and the sample show the calls.

* **Database:** describe the schema as a `belay_sqlite::Database` and resolve the path with `resolve_path`. Every write goes through `belay_sqlite::write`. A database records only how many migration steps it has had, so never edit, remove or reorder a step that has shipped; add a new one. A step must not begin, commit or roll back a transaction, because the library runs all the steps in one; a step with such a statement fails the upgrade. Savepoints and the `BEGIN ... END` of a trigger are fine.
* **Config file and cache directory:** `belay_core::config_path` and `belay_core::cache_dir` resolve them through `Env` (see "Config file and cache directory" in the contract). belay has no shared `--config`; pass your own flag's value to `config_path`, or `None`. Put the results in `Diagnostics::config` and `Diagnostics::cache`.
* **Git:** `belay-git` runs the `git` on the `PATH`, which must be 2.31 or later. `detect` gives a `Scope`, whose `root()` is the root checkout. `head` gives the commit hash and branch of a checkout. `resolve_commit` turns a revision into a full commit hash, and gives `None` for one that starts with `-` or `^` or holds a NUL byte, so it cannot pass as an option to git. `worktrees` lists a repository's worktrees, the root checkout first where git records one. A missing directory or one outside a repository gives `None`, `Scope::None` or an empty list. git that cannot run or fails is an error, and a tool that only records the repository can turn `Error::Git` into a warning, as the sample's `put` does. "Git scope" in the contract has the rules.
* **Server:** the `belay-discovery` crate documentation gives the startup order: 1. claim, 2. bind your listeners, 3. bind the socket, 4. run the answerer, and 5. drop the socket last. Clients use `query`. A `ServerStatus<T>` is a result a command can return as it is: give `T` a `belay_discovery::StatusText` (the text form, such as the URL) and `Reply::new(status)` prints the status as JSON, or `T`'s text.

### Schemas and docs

When the skill cannot hold a contract, give the tool two `local` commands, `schema [NAME]` and `docs [TOPIC]`, that are not `hidden_from_skill`, so the skill lists them. Build a `belay_cli::Contract` once and register each schema and prose topic:

* `.schema(name, summary, value)` takes a `serde_json::Value`. Derive it with `schemars` from the type the command prints (`serde_json::to_value(schemars::schema_for!(T))`) so it cannot drift. belay adds no `schemars` dependency.
* `.schema_text(name, summary, text)` takes a schema that is not JSON, such as a `.d.ts` file or a grammar.
* `.doc(name, summary, text)` takes a `&'static str` or a `String` built at run time.

The handlers return `contract.schema_reply(name.as_deref())` and `contract.docs_reply(topic.as_deref())` through `cli.finish`. A name that is empty, holds whitespace or is registered twice panics at registration. "Schemas and docs" in the contract says what is printed.

## 7. Copy the lint list

Copy [`crates/belay-cli/lints/clippy.toml`](../crates/belay-cli/lints/clippy.toml) to the tool's `clippy.toml`. You may add entries. It stops calls that bypass the adapter, such as `println!` and `std::env::var`. Allow one only where it is needed, with a written reason. When you update belay, add any new entries.

## 8. Package with Nix

`lib.mkTool` returns the package, the skill file and the checks of a tool. A flake that uses it:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
    # The same tag as the crates.
    belay.url = "github:jeffutter/belay/v0.2.0";
  };

  outputs = { self, nixpkgs, flake-utils, rust-overlay, crane, belay }:
    {
      homeManagerModules.default = belay.lib.mkServiceModule {
        inherit self;
        optionName = "mytool";
        pname = "mytool";
        envPrefix = "MYTOOL";
        subcommand = "serve";
        defaultPort = 7979;
        description = "mytool server";
      };
    }
    // flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs { inherit system; overlays = [ (import rust-overlay) ]; };
        craneLib = (crane.mkLib pkgs).overrideToolchain (p: p.rust-bin.stable.latest.default);
        tool = belay.lib.mkTool {
          inherit pkgs craneLib;
          src = pkgs.lib.fileset.toSource { root = ./.; fileset = ./.; };
          pname = "mytool";
          clippyToml = ./clippy.toml;
          nativeCheckInputs = [ pkgs.git ];
        };
      in
      {
        packages = {
          default = tool.package;
          inherit (tool) skill;
        };
        inherit (tool) checks;
      });
}
```

`src` must hold everything the build reads, including `clippy.toml` and the skill template. Nix sees only the files git knows, so `git add` them, `Cargo.lock` included, before `nix flake check`. Leave out the service module if the tool has no server.

| `mkTool` argument | Default | Meaning |
|---|---|---|
| `pkgs`, `craneLib`, `src`, `pname`, `clippyToml` | required | |
| `binary` | `pname` | Must accept `skill`, `skill --check <PATH>` and, unless `completions` is false, `completions bash`, `completions zsh` and `completions fish` |
| `completions` | `true` | Install completions generated by `binary`. Set it to `false` for a tool that has no `completions` command yet |
| `commonArgs` | `{ }` | crane arguments. `nativeBuildInputs` and `buildInputs` are appended to the defaults; every other key replaces the default |
| `clippyExtraArgs` | `--workspace --all-targets -- -D warnings` | A value of your own replaces all of it, so keep `--workspace` in a workspace with member crates |
| `clippyTestArgs` | `null` | When set, a second check `clippy-tests` runs clippy with these arguments. Use it to lint test code with some lints off: set `clippyExtraArgs` to `--workspace --lib --bins -- -D warnings` and this to `--workspace --tests -- -D warnings -A clippy::disallowed_methods -A clippy::disallowed_macros` |
| `nextestExtraArgs` | `--workspace` | |
| `nativeCheckInputs` | `[ ]` | Programs the tests need, for the `nextest` and `doctest` checks |
| `extraChecks` | `{ }` | Merged into `checks` |

It returns `package`, `skill` (a directory with `SKILL.md`) and `checks`: `build`, `clippy`, `clippy-tests` (only with `clippyTestArgs`), `doc` (the crate documentation, built with warnings as errors), `doctest` (the documentation tests of the workspace's libraries; it passes when there is none), `fmt`, `lints` (the lint list is complete), `nextest` and `skill`, and `completions` (the package holds a non-empty file for each of bash, zsh and fish; not present when `completions` is false or the build cannot run its own binary, as in a cross build).

The package installs the files with `installShellFiles`: `share/bash-completion/completions/<binary>.bash`, `share/zsh/site-functions/_<binary>` and `share/fish/vendor_completions.d/<binary>.fish`. These are the standard locations, so adding the package to `home.packages` or a Nix profile lets fish and bash-completion find them with no further setup; zsh finds them when the profile's `share/zsh/site-functions` is on its `fpath`. With `programs.zsh.enable`, home-manager adds each profile's `share/zsh/site-functions` to `fpath` and runs `compinit` (unless `enableCompletion` is false or oh-my-zsh or prezto is in use); without it, add the directory to `fpath` before `compinit` yourself.

`lib.mkServiceModule` returns a Home Manager module that runs `<binary> <subcommand> --port <port>` as a systemd user service on Linux or a launchd agent on macOS.

| Argument | Default |
|---|---|
| `self`, `optionName`, `pname`, `envPrefix`, `subcommand`, `defaultPort`, `description` | required |
| `binary` | `pname` |
| `logName` | `optionName`; names the log files on macOS |
| `restartSec` | `5`; seconds before systemd restarts the server, used on Linux. `null` takes systemd's 100 ms, with which a server that fails at once stops being restarted |
| `path` | none; a function from `pkgs` to the packages the server runs by name |

The module defines `services.<optionName>` with `enable`, `package` (default: the flake's default package), `port`, `extraArgs` and `environment` (further variables for the server, such as `{ MYTOOL_LOG = "debug"; }`). It sets `<PREFIX>_DB` to `<XDG data home>/<pname>/<pname>.db`, so `pname` must be the tool's name for the server and the command line to find the same database.

## 9. Use the workflows

Pin each reusable workflow by commit hash.

```yaml
on: [push, pull_request]

permissions:
  contents: read

jobs:
  ci:
    uses: jeffutter/belay/.github/workflows/rust-ci.yml@<commit>
    with:
      cachix-name: <your cache>
    secrets:
      CACHIX_AUTH_TOKEN: ${{ secrets.CACHIX_AUTH_TOKEN }}
```

Every input below is optional unless marked. `cachix-name` is the Cachix cache to use and defaults to `jeffutter`, so set your own. The `CACHIX_AUTH_TOKEN` secret is optional.

| Workflow | Inputs (default) | Caller permissions |
|---|---|---|
| `rust-ci.yml`: `nix flake check`, and `nix build` | `flake-dir` (`.`), `build` (`true`), `os` (`'["ubuntu-latest","macos-latest"]'`), `cachix-name` | `contents: read` |
| `rust-audit.yml`: audit of `Cargo.lock` | `working-directory` (`.`). No secret and no `cachix-name` | `contents: read` |
| `rust-release.yml`: build and package for x86_64 Linux and aarch64 macOS | `binary` (required), `manifest-dir` (`.`), `flake-dir` (`.`), `env-command` (empty; prints `NAME=value` lines for the cargo build), `publish` (`true`), `cachix-name` | `contents: write` to publish, else `contents: read` |

The audit workflow fails when `cargo audit` finds a vulnerable dependency; warnings, such as an unmaintained crate, pass. It opens no issue and creates no check run, so a failed scheduled run is the notice. A caller that granted `checks: write` for it can drop that.

The release workflow runs `nix build` and `nix flake check`, then builds with `cargo build --release --locked`. Each platform uploads its archive and checksum as a workflow artifact, named `<binary>-<os>-<architecture>`. With `publish: true` one job then attaches them all to a GitHub release, so call it for a tag; if a platform fails to build, there is no release. With `publish: false` the run ends with the artifacts.

## 10. Test the binary

`check_binary` runs the built tool and checks what every tool shares. It covers the parse error message and the choice between text and JSON. It also prints the skill, requires its header to name the tool, and checks it back.

A test cannot import a binary crate, so compile `main.rs` into the test again. That gives it `mytool::TOOL`, `mytool::skill()` and `mytool::Command::specs()`, once `TOOL` and `Command` are `pub(crate)`, as `skill` already is. `tests/contract.rs`:

```rust
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod mytool;

use std::path::Path;

use belay_test::{Binary, check_binary};

#[test]
fn the_binary_meets_the_shared_contract() {
    check_binary(Binary {
        path: Path::new(env!("CARGO_BIN_EXE_mytool")),
        tool: &mytool::TOOL,
        // Succeeds on an empty database and prints a result, whose text form
        // is not also valid JSON, as a bare count is.
        ok: &["greet", "you"],
        // Does not parse.
        bad: &["--nope"],
    });
}

#[test]
fn the_commands_in_the_skill_parse() {
    belay_skill::testing::assert_prose_parses(&mytool::skill());
}
```

`check_binary` needs the tool to have `skill [--check <PATH>]`, and it needs pseudo-terminals. `assert_prose_parses` fails when a command in the skill's prose no longer parses. It reads fenced and indented blocks and is not a shell: its documentation says what it leaves unchecked.

### Your own runs

Isolate every run from the caller's environment: tests run inside an agent session see the agent markers, a machine's locale or git settings change what a tool writes or discovers, and its XDG variables name the real config and cache. `isolated_command` builds a `Command` that removes these and puts `HOME`, the XDG base directories and the database inside the directory you give it, as `check_binary` does. It takes the binary, the `ToolInfo`, the directory to run in, and any further variables to remove; pass `&[]` unless you know of one. The result is an ordinary `Command`, so add arguments, streams and variables (`Command::env`) yourself.

`run_in_terminals` runs a `Command` with pseudo-terminals on some streams. A `Terminals` says which. A stream that isn't a terminal is a pipe, and standard input that isn't one is `/dev/null`. It also takes a timeout, and returns the exit status and both output streams, which convert into the `std::process::Output` that `assert_error` and `assert_status` take. Add to `tests/contract.rs`, with `submit` standing for a command of yours that reads standard input:

```rust
use std::{process::Output, time::Duration};

use belay_core::Category;
use belay_test::{Terminals, assert_error, isolated_command, run_in_terminals};

#[test]
fn a_terminal_standard_input_is_refused_before_it_is_read() {
    let directory = tempfile::tempdir().unwrap();
    let binary = Path::new(env!("CARGO_BIN_EXE_mytool"));
    let mut command = isolated_command(binary, &mytool::TOOL, directory.path(), &[]);
    command.args(["submit", "-"]);
    let terminals = Terminals {
        stdin: true,
        ..Terminals::default()
    };

    let captured = run_in_terminals(command, terminals, Duration::from_secs(10)).unwrap();

    let output = Output::from(captured);
    assert_error(&output, Category::Usage);
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("cannot read standard input from a terminal"));
}
```

A terminal is 24 rows by 80 columns. `run_in_terminals` never writes to an input terminal, so a command that reads one waits for the timeout; what a command writes to it is discarded. At the timeout it kills the process group of the command, so a process that moved to another group or session is left running. The command runs in a session of its own, so it cannot reach your terminal through `/dev/tty`, and Ctrl-C there does not reach it. A terminal stream is captured with every carriage return removed, those the terminal adds to each newline and any the command writes.

### Tests to write yourself

`check_binary` cannot set up your tool's data, so write these yourself, with `assert_error` and `assert_status`. The sample's [`contract.rs`](../examples/sample/tests/contract.rs) shows each:

* **Conflict:** a write from an old revision fails with `conflict` and doesn't change anything.
* **Refusal:** a forbidden action fails with `refused` and doesn't change anything.
* **Timeout:** a wait that runs out prints its result and ends with status 7.
* **Roles:** every command whose record limits it to one role refuses the other. Driving the test from `Command::specs()` makes a new limited command fail the test until it is covered.

## Upgrading from v0.2.0

What changes for a tool that was built on v0.2.0. The sections above and [the contract](contract.md) have the full rules.

### Do these

* **`global_args!` takes the tool.** Replace `belay_cli::global_args!("SAMPLE", human = "human");` with `belay_cli::global_args!(TOOL);`, where `TOOL` is the `ToolInfo` you give to `Cli::parse`.
* **Regenerate installed skill files.** The reference text and usage lines changed, so `skill --check` reports `different`.
* **Run your tests.** `assert_prose_parses` reads more of the prose, such as a command after `$`, `if` or a pipe, so fix the commands it now refuses. `generate` and `check` fail when a slot is given twice. `check_binary` requires `skill` to print a header that names the tool.
* **Restart running servers, and end other running copies of the tool.** Where the database path is a symlink, the socket and lock files are now named after its target.

### Check whether these apply

| Change | What to do |
|---|---|
| Positional text shaped like a long flag, `--word` or `--word=...`, is a `usage` error unless it follows `--` | Put `--` before such a text in scripts |
| `belay-git` reports a git that fails, as on a `safe.directory` refusal, as `Error::Git` (`unavailable`, exit 6) where it answered "no repository". A directory that cannot be looked up is `Error::Dir` | Handle the error. To go on without the repository, turn `Error::Git` into a warning |
| `belay-git` ignores `GIT_DIR`, `GIT_WORK_TREE` and the other variables that choose a repository | Pass the directory you mean |
| `core.worktree` naming no directory is an `unavailable` error from the main checkout; a linked worktree ignores the setting | Nothing, unless you relied on the old answer |
| `head` gives a branch without a `heads/` prefix; `resolve_commit` gives `None` for a revision that starts with `^` or holds NUL; `worktrees` lists the checkout of a submodule or separate git directory, not the git directory | Nothing |
| A failing migration step is `Error::Migration`, which names the step, not `Error::Sqlite`. So are rows that only the upgrade would break, which were `Error::ForeignKeys`. All are `storage` | Match `Migration` if you matched one of the others for these |
| A migration step that begins, commits or rolls back a transaction fails the upgrade | Remove the statement. A database that already ran the step does not run it again |
| An upgrade replaces any authorizer that `setup` set, and removes it | Set your authorizer after `open` returns |
| New `Error::ReadOnlyDirectory`; an open that only has to switch to WAL gives up after about 5 seconds, as `busy` | Nothing |
| `rusqlite_migration` is no longer used. Versions are still recorded in `user_version` | Nothing |
| A second SIGINT ends the process at once. A server that holds its shutdown future owns the signals: the first stops no `run_async` in its process, and a second ends the process | A server ends its own `run_async` calls that do not finish by themselves |
| In `<PREFIX>_LOG`, a word without `=` that is not a level gives the level `info`, not a target of that name | Write `hyper=trace` for a target |
| `caller_with_role` records the reason `forced`, which `doctor` output shows | Nothing |
| `write_tree` refuses a path given twice, two names the file system takes for one, and a target that is a file (`refused`, exit 4). A replaced file keeps its permissions. Outside Linux, the directories on the way to a file must be readable | Give each path once |
| A discovery query gets `Error::Query` for an empty reply, and where a server holds the lock but refuses the connection, which read as not running | Nothing |
| `isolated_command` also removes every `GIT_*` variable, `CI`, the color variables and `XDG_RUNTIME_DIR`, `XDG_CONFIG_DIRS` and `XDG_DATA_DIRS`; puts the other XDG base directories in the run's directory; and sets `GIT_CONFIG_NOSYSTEM=1` | Set what a test needs with `Command::env` |
| `run_in_terminals` runs the command in a session of its own, with terminals of 24 rows by 80 columns, and a timeout kills its process group | Update tests that expect another size or your terminal |
| The service module's `restartSec` defaults to `5` and it has a new `environment` option | Pass `restartSec = null` for systemd's delay |
| `mkTool`'s `clippyExtraArgs` and `nextestExtraArgs` default to the whole workspace | Add `--workspace` to values of your own; fix what member crates now fail |
| `mkTool` has a new check, `doctest`, which runs the documentation tests of the workspace's libraries | Fix the examples that fail |
| The audit workflow needs only `contents: read` and opens no issue | Drop `checks: write`; watch for failed scheduled runs |
| The release workflow publishes once, after both platforms build | Nothing |
