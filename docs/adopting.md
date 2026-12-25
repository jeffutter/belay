# Adopting belay

How to build a tool on belay. [The contract](contract.md) says how the result behaves. [`examples/sample`](../examples/sample/src/main.rs) is a complete tool that does everything below.

## 1. Add the crates

Take the crates you need from one tag, the same for all of them:

```toml
[dependencies]
belay-cli = { git = "https://github.com/jeffutter/belay", tag = "v0.2.0" }
belay-core = { git = "https://github.com/jeffutter/belay", tag = "v0.2.0" }
belay-skill = { git = "https://github.com/jeffutter/belay", tag = "v0.2.0" }
clap = { version = "4.6", features = ["derive", "env"] }
serde_json = "1"

[dev-dependencies]
belay-test = { git = "https://github.com/jeffutter/belay", tag = "v0.2.0" }
```

The tags on this page name the latest release, but the page describes the library in the source tree that holds it, which can be ahead of that release. If something described here is missing from the tag, read this page as it is at the tag.

Add `belay-sqlite`, `belay-git` and `belay-discovery` the same way when the tool needs them. `belay-sqlite` re-exports `rusqlite`. The derives of `belay-macros` come through `belay-core`. belay declares Rust 1.89 as its minimum version and is written for Linux and macOS.

## 2. Write `main` in order

1. `Cli::parse` with `args_from_process()` and `env_from_process()`. On `Err`, return that status.
2. Run the command, inside `run_async` if it waits.
3. Return `cli.finish` of its result.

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
* `cli.init_logging()` sends `tracing` events to standard error at the level in `<PREFIX>_LOG` (`RUST_LOG` syntax; default `info`, also for a value that does not parse; a word without `=` must be a level, so a whole target is `hyper=trace`). Use `tracing::info!` and its siblings for lines that are neither a result nor a warning, such as a server's start-up and per-request lines.

Commands that wait run inside `run_async`, which ends the process on SIGINT. Do not block inside the future: SIGINT is seen when it next waits, and only a second one ends a process that does not. A server builds its own runtime and stops on `belay_cli::shutdown_signal()`, which completes on SIGINT or SIGTERM; a second signal then ends the process at once. Call it before the result that says the server is ready, as `serve` in the sample does.

A command that writes files for the caller, such as `get --out`, uses `belay_cli::write_tree(dir, files)`. It checks every path and everything already on disk before it writes anything, and refuses two files under one name, also a name the file system takes for another by its case or Unicode form; it never follows a symlink below `dir`, and replaces each file atomically, keeping the permission bits of the old one. A refusal is `Category::Refused` and a failed write is `Category::Storage`. `TreeError` maps each to its `Category`, so wrap it in the tool's error type.

`Category`, `Status`, `FormatReason`, `RoleReason` and `TextCause` are `#[non_exhaustive]`: a tool mostly builds them (through `Categorize`), and a `match` on one needs a wildcard arm so a new variant does not break the tool. The error types are `#[non_exhaustive]` too, because causes are added over time and a tool mostly receives them and maps them through `Categorize`: `PathError` and `ResolveError` in belay-core; `CliError`, `ContractError`, `FlagCause` and `TreeError` in belay-cli; and `Error` in belay-git, belay-sqlite, belay-discovery and belay-skill. Match on one with a wildcard arm. `Format`, `ServerReport`, `Role`, `RolesAllowed`, `Scope`, `SkillState`, `Source` and `ContractReply` are closed, each a fixed set that a tool can match exhaustively.

## 3. Keep the logic separate and record each command

Put command logic in its own module. It takes typed input and returns typed output, and does not parse arguments, print, exit, or read standard input, the environment or the working directory. Its error type has a `Categorize`, which picks the error code and exit status. An error's own text should not repeat its source, because belay appends the causes. See [`logic.rs`](../examples/sample/src/logic.rs).

Derive `Specs` on the command enum. Each command gets a record:

| Variant | `#[belay(...)]` |
|---|---|
| A command without subcommands | Required, with exactly one of `reads`, `writes`, `local` |
| A group: `#[command(subcommand)]` on a newtype variant, or on its only named field when that is not an `Option` | None, or `hidden_from_skill` |
| A variant with an `Option` subcommand field | Required, with exactly one of `reads`, `writes`, `local` |

`local` is for a command that runs as a process on the caller's machine, such as a server or skill output. The optional keys are `mcp`, `needs_dir`, `human_only`, `agent_only` and `hidden_from_skill`.

The derive rejects a required subcommand field next to other fields, `rename_all`, flattened, external and skipped subcommands, aliases, `id`, and the `#[clap]` and `#[structopt]` spellings. It sees only the enum, so it misses a subcommand declared inside the `Args` struct of a newtype variant, and builder settings that change whether a command runs by itself. Compare the records with the `clap` command tree in a test if you use either.

A record only describes the rule. The logic must refuse the wrong role itself.

## 4. Take long text through the text types

Declare each long field once, then flatten the type that matches its forms:

```rust
use belay_cli::{Input, MIB, PositionalText, text_name};

text_name!(Body, "body", "BODY", "The text, or `-` for stdin", MIB);

#[derive(clap::Args)]
struct Put {
    #[command(flatten)]
    body: PositionalText<Body>,
}

fn body(put: Put) -> Result<String, belay_cli::TextError> {
    put.body.resolve(&mut Input::stdin())
}
```

| Type | Forms | Gives |
|---|---|---|
| `TextArg` | `--<name>`, `--<name>-file` | `Option<String>` |
| `PositionalText` | positional, `--<name>-file` | `String` |
| `OptionalPositionalText` | positional, `--<name>-file` | `Option<String>` |
| `RepeatedText` | `--<name>`, `--<name>-file`, repeatable | `Vec<String>` |
| `TitlePositional` | positional | `String` |
| `TitleFlag` | `--<name>` | `Option<String>` |
| `ByteSource` | `PATH` positional | `Source`: bytes from standard input, or a path |

`PositionalText` and `OptionalPositionalText` must be the last positional of their command, so a command has at most one of them. `--<name>-file` does not fill the positional's place, so `--body-file f extra` gives `extra` to the text and fails as a conflict, although the usage line shows that call.

`ByteSource` takes no `text_name!`. Its argument is always `PATH`, and its `resolve` takes the limit as an argument. `PATH` is always required, also in an `Option<ByteSource>`. The help it shows describes a file, a directory of them, or standard input. When your argument is something else, write your own sentence with `source_help!` and name it on the field, as in `ByteSource<ImportPath>`. The reading rules stay in belay either way. A text name must not be the name of a shared flag. When a command has several of these, create one `Input` and pass it to each `resolve`, so that a second read of standard input is refused. Before resolving, `ByteSource::is_stdin` says whether the caller named `-`, and `ByteSource::path` gives the path as written. Neither reads nor opens anything. Use them when a `-` needs a companion flag, so that a wrong call is refused instead of draining the caller's pipe up to the limit.

`Cli::parse` refuses a positional text that looks like a long flag, such as a mistyped `--jsno`, unless it follows `--` (see "Text input" in the contract). The types alone do not, so parse through `Cli::parse`.

`resolve` fails with a `TextError`. Its `field` is the argument (`TextName::NAME`, or `path` for a `ByteSource`) and its `cause`, a `TextCause`, says what went wrong. The error's own text is the field, and belay appends the cause. The tool doesn't need a wrapper to produce `description: the input is empty`.

## 5. Return results that report and render

`Report` and `Render` cover a result. `Report` gives its status (`Done`, `Findings` or `TimedOut`) and its warnings. For a result that is always done and has no warnings, derive it:

```rust
#[derive(belay_core::Report)]
#[report(done)]
struct Saved {
    id: u32,
}
```

`Render` gives the JSON form and the text form. It also has `raw`, which defaults to `None`. Override it to return bytes that replace both formats. `Diagnostics` in `belay-core` is a ready result for a `doctor` command. A `doctor` that finds its setup broken pushes each problem, as one line of text, onto `Diagnostics::problems`. The result then ends as `Findings` with exit 1, and the problems show in the JSON `problems` array and as `problem:` lines in the text form. A part such as `database` that reports a problem does not count by itself; the tool decides. `config`, `cache` and `problems` are among the reserved keys, so they cannot be `tool_fields` keys. A long-running command can report to a `Progress`: the logic takes `&dyn Progress` and calls `report(done, total, message)`, and the adapter passes `&cli.progress()`. That draws a bar on a terminal and nothing for an agent, a pipe or the JSON format (see "Progress" in the contract).

```rust
let progress = cli.progress();
let result = run_async(logic::wait(&ctx, input, &progress));
```

A tool that logs calls `cli.init_logging()`, so its log lines do not tear the bar.

A command with several result types returns a `Reply`. It holds any `Render` value (`Reply::new(result)`) and delegates to it. That saves the tool a wrapper of its own, since Rust doesn't let a tool write `Render` for `Box<dyn Render>`. `RawText` is a result of plain text written unchanged in both formats, with the status the command ends with: `RawText::line(text)`, `RawText::line_findings(text)` (exit 1), `RawText::done(bytes)`, `RawText::findings(bytes)`, and `RawText::empty()` for a command that doesn't print anything.

## 6. Add a server, database, variable and skill as needed

* **Database:** describe the schema as a `belay_sqlite::Database` and resolve the path with `resolve_path`. Every write goes through `belay_sqlite::write`. A database records only how many migration steps it has had, so never edit, remove or reorder a step that has shipped; add a new one. A step must not contain `BEGIN`, `COMMIT`, `END` or `ROLLBACK`, because the library runs all the steps in one transaction.
* **Config file and cache directory:** `belay_core::config_path` and `belay_core::cache_dir` resolve them through `Env`, with the same rules as the database path (see "Config file and cache directory" in the contract). belay has no shared `--config`; pass your own flag's value to `config_path`, or `None`. Put the results in `Diagnostics::config` and `Diagnostics::cache`.
* **A variable for one of your own flags:** `env_flag!` gives a flag of your own the same treatment the shared flags get. Declare the flag as an `Option`, with no `env` on it. In the adapter, `stated` answers with the command line when the flag was given, and reads `<PREFIX>_<NAME>` through `Env` when it was not. An empty variable counts as unset, and one the type refuses is a `usage` error that reports the variable. Keep the default on the code side of the call, where it stays next to the lookup.

  ```rust
  belay_cli::env_flag!(Port, "port", "PORT");

  #[derive(clap::Args)]
  struct Serve {
      /// The port to listen on (`SAMPLE_PORT`). The default is 7979.
      #[arg(long, value_name = "PORT")]
      port: Option<u16>,
  }

  fn port(cli: &belay_cli::Cli, flag: Option<u16>) -> Result<u16, belay_cli::FlagError> {
      Ok(belay_cli::stated::<Port, u16>(flag, cli.tool(), cli.env())?.unwrap_or(7979))
  }
  ```

  Show the variable in the flag's help with `variable::<Port>(&TOOL)`, so the text cannot drift from the lookup. Do not use `clap`'s `env`. It reads the process environment rather than the `Env` belay was given. It also refuses a variable that is set but empty, where belay counts it as unset. A `ValueEnum` type has no `FromStr`, so give `stated_with` its parser, `|text| Color::from_str(text, false)`, with `clap::ValueEnum` in scope. Both refuse a variable that is not UTF-8, also for a path: to take any path, as `--db` does, read `Env::get_os` with the name from `variable`. Do not use `Env::get` for a value you check, because it reads bytes that are not UTF-8 as unset.
* **Git:** `belay-git` runs the `git` on the `PATH`, which must be 2.31 or later. Each function below gives `None`, `Scope::None` or an empty list for a missing directory or one outside a repository. It fails when git cannot be started, when git itself fails (`Error::Git`, such as a `safe.directory` refusal, which is not the same as being outside a repository), or when a directory or a reported path cannot be used. A tool that only records the repository can turn `Error::Git` into a warning, as the sample's `put` does.
  * `belay_git::detect` gives a `Scope`. `Scope::root()` gives its root checkout, or `None` for `Scope::None`.
  * `head` gives the commit hash and branch of a checkout.
  * `resolve_commit` turns a revision into a full commit hash. A revision that starts with `-` or `^`, or holds a NUL byte, gives `None`, so it cannot pass as an option or an exclusion to git.
  * `worktrees` lists a repository's worktrees as canonical paths, the root checkout first and named as `detect` names it, leaving out prunable ones. See its documentation for bare repositories and separate git directories.
* **Server:** the `belay-discovery` crate documentation gives the startup order: 1. claim, 2. bind your listeners, 3. bind the socket, 4. run the answerer, and 5. drop the socket last. Clients use `query`. A `ServerStatus<T>` is a result a command can return as it is. Give `T` a `belay_discovery::StatusText` (the text form, such as the URL) and `Reply::new(status)` prints the status as JSON, or `T`'s text.
* **Skill:** build a `belay_skill::Skill` from a template and the command records, and give the tool the command `skill [--check <PATH>]`.
* **Completions:** give the tool a `local`, `hidden_from_skill` command `completions <shell>` with a `belay_cli::Shell` argument (`#[arg(value_enum)]`). Its handler returns `belay_cli::Completions::new(Root::command(), shell, TOOL.name)` through `cli.finish`. `mkTool` runs it at build time (see step 8).
* **Schemas and docs:** when the skill cannot hold a contract, build a `belay_cli::Contract` once and register each schema with `.schema(name, summary, value)` and each prose topic with `.doc(name, summary, text)`. `.doc` takes a `&'static str` or a `String` built at run time. A schema is a `serde_json::Value`, or text registered with `.schema_text(name, summary, text)` (a `.d.ts` file or a grammar) that `schema NAME` prints as it is in both formats, adding a final newline if it has none; derive it with `schemars` from the type the command prints (`serde_json::to_value(schemars::schema_for!(T))`) so it cannot drift. belay adds no `schemars` dependency. Give the tool two `local` commands, `schema [NAME]` and `docs [TOPIC]`, that are not `hidden_from_skill`, whose handlers return `contract.schema_reply(name.as_deref())` and `contract.docs_reply(topic.as_deref())` through `cli.finish`. The skill reference then lists them. A duplicate or empty name panics at registration. See the sample.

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

`src` must hold everything the build reads, including `clippy.toml` and the skill template. Leave out the service module if the tool has no server.

| `mkTool` argument | Default | Meaning |
|---|---|---|
| `pkgs`, `craneLib`, `src`, `pname`, `clippyToml` | required | |
| `binary` | `pname` | Must accept `skill`, `skill --check <PATH>` and, unless `completions` is false, `completions bash`, `completions zsh` and `completions fish` |
| `completions` | `true` | Install completions generated by `binary`. Set it to `false` for a tool that has no `completions` command yet |
| `commonArgs` | `{ }` | crane arguments. `nativeBuildInputs` and `buildInputs` are appended to the defaults; every other key replaces the default |
| `clippyExtraArgs` | `--workspace --all-targets -- -D warnings` | A value of your own replaces all of it, so keep `--workspace` in a workspace with member crates |
| `clippyTestArgs` | `null` | When set, a second check `clippy-tests` runs clippy with these arguments. Use it to lint test code with some lints off: set `clippyExtraArgs` to `--workspace --lib --bins -- -D warnings` and this to `--workspace --tests -- -D warnings -A clippy::disallowed_methods -A clippy::disallowed_macros` |
| `nextestExtraArgs` | `--workspace` | |
| `nativeCheckInputs` | `[ ]` | Programs the tests need. This argument sets them for the `nextest` check |
| `extraChecks` | `{ }` | Merged into `checks` |

It returns `package`, `skill` (a directory with `SKILL.md`) and `checks`: `build`, `clippy`, `clippy-tests` (only with `clippyTestArgs`), `doc` (the crate documentation, built with warnings as errors), `fmt`, `lints` (the lint list is complete), `nextest` and `skill`, and `completions` (the package holds a non-empty file for each of bash, zsh and fish; not present when `completions` is false or the build cannot run its own binary, as in a cross build).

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

```rust
use std::path::Path;

use belay_core::ToolInfo;
use belay_test::{Binary, check_binary};

const TOOL: ToolInfo = ToolInfo {
    name: "mytool",
    env_prefix: "MYTOOL",
    human_role: Some("human"),
    version: env!("CARGO_PKG_VERSION"),
};

#[test]
fn the_binary_meets_the_shared_contract() {
    check_binary(Binary {
        path: Path::new(env!("CARGO_BIN_EXE_mytool")),
        tool: &TOOL,
        // Succeeds on an empty database and prints a result, whose text form
        // is not also valid JSON, as a bare count is.
        ok: &["greet", "you"],
        // Does not parse.
        bad: &["--nope"],
    });
}
```

It needs the tool to have `skill [--check <PATH>]`, and it needs pseudo-terminals.

`run_in_terminals` gives a command of your own the same terminals. It takes a `std::process::Command`, a `Terminals` saying which streams are pseudo-terminals, and a timeout, and returns the exit status and both output streams. A stream that isn't a terminal is a pipe, and standard input that isn't one is `/dev/null`. A terminal is 24 rows by 80 columns. It never writes to an input terminal, so a command that reads one waits for the timeout; what a command writes to it is discarded. At the timeout it kills the command and the processes it started. The command runs in a session of its own, so it cannot reach your terminal through `/dev/tty`, and Ctrl-C there does not reach it. A terminal stream reports each newline without the carriage return the terminal adds to it. The result converts into a `std::process::Output`, which `assert_error` and `assert_status` take.

```rust
use std::{path::Path, process::Command, time::Duration};

use belay_test::{Terminals, run_in_terminals};

#[test]
fn a_terminal_standard_input_is_refused_before_it_is_read() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mytool"));
    command.args(["submit", "-"]);
    let captured = run_in_terminals(
        command,
        Terminals {
            stdin: true,
            ..Terminals::default()
        },
        Duration::from_secs(10),
    )
    .unwrap();

    assert!(!captured.status.success());
}
```

It cannot set up your tool's data, so write these tests yourself, with `assert_error` and `assert_status`. [`contract.rs`](../examples/sample/tests/contract.rs) shows each:

* **Conflict:** a write from an old revision fails with `conflict` and doesn't change anything.
* **Refusal:** a forbidden action fails with `refused` and doesn't change anything.
* **Timeout:** a wait that runs out prints its result and ends with status 7.
* **Roles:** every command whose record limits it to one role refuses the other. Driving the test from `Command::specs()` makes a new limited command fail the test until it is covered.

Also call `belay_skill::testing::assert_prose_parses` on the skill. It fails when a command in its prose no longer parses. It reads fenced and indented blocks and is not a shell: its documentation says what it leaves unchecked.

Isolate every run from the caller's environment: tests run inside an agent session see the agent markers, a machine's locale or git settings change what a tool writes or discovers, and its XDG variables name the real config and cache. `isolated_command` builds a `Command` that removes these and puts `HOME`, the XDG base directories and the database inside the directory you give it, so `check_binary` and your own checks start from the same place. It takes the binary, the `ToolInfo`, the directory to run in, and any further variables to remove. Pass `&[]` unless you know of one:

```rust
use std::{path::Path, process::Stdio};

use belay_test::isolated_command;

let mut command = isolated_command(Path::new(env!("CARGO_BIN_EXE_mytool")), &TOOL, dir, &["MYTOOL_LOCAL"]);
command
    .args(["list"])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
```

The result is an ordinary `Command`: it has the arguments, streams and other variables you add yourself. To set a variable rather than remove it, use `Command::env` on it.
