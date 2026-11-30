# belay phase 1 plan: build belay

* **Status:** Draft, not reviewed
* **Date:** 2026-11-29
* **Design:** [belay-design.md](belay-design.md). Where this plan and the design differ, the differences are listed under "Needs a decision".
* **Written against:** scree 0.6.0 (`e8e35d9`), cairn `fce138f` (7 commits past v0.2.1), `rusqlite_migration` 2.9.0 source

Paths are relative to the belay repository, today `~/src/human-ai-cli`. scree, cairn and home-manager stay as they are in this phase.

## Needs a decision

| # | Question | This plan assumes |
|---|---|---|
| 1 | `cairn submit PATH` and `edit PATH` read raw bytes from standard input when PATH is `-`. The design covers text only, and the lint list bans reading standard input in a tool | belay-cli gains `ByteSource` |
| 2 | scree `list`, `graph`, `streams`, `next` and `decisions` sweep closed worktrees, which writes. What does their record say? | `writes` |
| 3 | The design's crate table does not allow `sha2` or `signal-hook` | `belay-skill` may use `sha2`, and `belay-cli` may use `signal-hook` |
| 4 | Shared flags read `<APP>_*` through clap today, which rejects some empty values | belay-core reads the shared variables itself. Tool-specific variables such as `CAIRN_PORT` are cleared when empty by an `unsafe` startup call |
| 5 | The belay repository becomes public in step 3. `docs/designs/` names private home-manager workflows | Decide before publishing which documents are pushed |

## Facts checked for this plan

| Fact | Evidence |
|---|---|
| `rusqlite_migration` 2.9.0 needs `rusqlite ^0.43.0`, which both tools use | crates.io dependency list, both `Cargo.toml` files |
| It runs all pending steps in one transaction, and `M::foreign_key_check()` checks before commit | its `src/lib.rs` (`goto_up`), `src/fk_check.rs` |
| It reads `user_version` before the transaction, which is deferred unless the connection says otherwise | its `src/lib.rs` (`goto`, `to_latest`) |
| It refuses a newer database with `DatabaseTooFarAhead` | same |
| It requires Rust 1.89 | its `Cargo.toml` |
| scree migrations are plain SQL files, and cairn's are SQL constants | `scree/src/db.rs`, `cairn/src/db.rs` |
| Only `decision answer` is limited to one role | `require_human` is called in `answer`, `scree/src/decision.rs` |
| scree's skill omits `skill`, `project`, `sweep`, `archive`, `unarchive`. cairn's omits `serve`, `skill` | `OMITTED` in each `src/skill.rs` |
| `scree` clears empty `SCREE_*` variables at startup. cairn does not | each `src/main.rs` |

The design's condition on `rusqlite_migration` (it must support the foreign key check) is met on the evidence of the source. Step 2 still tests it.

## Step 1: express every command

This step is the drop test. Stop for a decision if it fails.

### Files

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `.gitignore`, `flake.nix`, `flake.lock`, `.envrc` | Create. Workspace of `belay-core`, `belay-macros`, `belay-cli` (others join in step 2), edition 2024, `rust-version = "1.89"`, version `0.1.0`, MIT. Dev shell with stable Rust, nextest, clippy, rustfmt |
| `crates/belay-core/Cargo.toml`, `src/lib.rs`, `src/spec.rs` | Create. Command records |
| `crates/belay-macros/Cargo.toml`, `src/lib.rs`, `src/specs.rs` | Create. `Specs` derive |
| `crates/belay-macros/tests/ui.rs`, `tests/ui/*.rs`, `*.stderr` | Create. Missing record, unsupported naming |
| `crates/belay-cli/Cargo.toml`, `src/lib.rs`, `src/text.rs`, `src/global.rs` | Create. Text types, `ByteSource`, `global_args!` |
| `crates/belay-cli/tests/inventory/main.rs`, `scree.rs`, `cairn.rs`, `cases.rs` | Create. Both command trees and parse cases |
| `scripts/check-inventory.sh` | Create. Runs the same cases against current `scree` and `cairn` builds on a temporary database |

### Records

```rust
pub enum RolesAllowed { Any, HumanOnly, AgentOnly }
pub struct CommandSpec {
    pub path: Vec<&'static str>,   // ["criteria", "add"]
    pub mcp: bool,
    pub roles: RolesAllowed,
    pub needs_dir: bool,
    pub writes: bool,
    pub in_skill: bool,
    pub local: bool,
}
pub trait Specs { fn specs() -> Vec<CommandSpec>; }
```

Attribute keys: exactly one of `reads`, `writes`, `local`; optionally `mcp`, `needs_dir`, `human_only`, `agent_only`, `hidden_from_skill`. A variant with a subcommand field takes only `hidden_from_skill`, which hides the group. A command with flags and an optional child has a record on both. Names follow `clap` kebab case or `#[command(name = "...")]`. `rename_all`, flattened subcommands and name aliases are build errors.

scree (`dir` = `needs_dir`, `hidden` = `hidden_from_skill`):

| Commands | Record |
|---|---|
| `show`, `web status` | reads |
| `edit`, `ready`, `draft`, `reorder`, `release`, `abandon`, `reopen`, `criteria add`, `criteria rm`, `check`, `uncheck`, `dep add`, `dep rm`, `comment add`, `comment rm`, `comment edit`, `decision add` | writes |
| `add`, `list`, `graph`, `streams`, `start`, `next`, `move`, `done`, `link`, `decisions`, `decision link`, `decision unlink`, `decision supersede` | writes, dir |
| `decision answer` | writes, dir, human_only |
| `project relink`, `sweep` | writes, dir, hidden (`project` hidden as a group) |
| `archive`, `unarchive` | writes, hidden |
| `tui` | local, dir |
| `web` | local |
| `skill` | local, hidden |

cairn:

| Commands | Record |
|---|---|
| `view`, `status`, `outline`, `embeds` | reads |
| `get`, `list`, `comment list` | reads, dir |
| `submit`, `edit` | writes, dir |
| `comment add`, `comment resolve`, `comment reopen`, `delete` | writes |
| `serve`, `skill` | local, hidden |

No command is offered over MCP.

### Text types

```rust
pub trait TextName { const NAME: &'static str; const HELP: &'static str; const LIMIT: u64; }
text_name!(Description, "description", "Description text", MIB);

pub struct Input { /* standard input, usable once */ }
impl Input {
    pub fn stdin() -> Input;
    pub fn from_reader(r: Box<dyn Read>, is_terminal: bool) -> Input;
}

// resolve(self, &mut Input) returns:
TextArg<N>                // --n | --n-file            Result<Option<String>, TextError>
PositionalText<N>         // N | --n-file, required    Result<String, TextError>
OptionalPositionalText<N> // N | --n-file              Result<Option<String>, TextError>
RepeatedText<N>           // --n, --n-file, repeated   Result<Vec<String>, TextError>
TitlePositional<N>        // N, inline or -            Result<String, TextError>
TitleFlag<N>              // --n, inline or -          Result<Option<String>, TextError>
ByteSource                // PATH or -                 path(), or read(&mut Input, limit)
```

* Each type implements `clap::Args` and `FromArgMatches` by hand. Each registers an argument group whose id is `N::NAME`. A sibling argument refers to that id, as in `conflicts_with = "answer"`. Argument ids are `<name>_inline` and `<name>_file`. A name equal to a shared flag id (`text`, `json`) is rejected in a test.
* `RepeatedText` orders values by argument index across both flags.
* Rules: UTF-8; strip one trailing `\n` or `\r\n` from standard input or a file; empty standard input or file is `usage`; empty inline reaches the caller. Terminal standard input and a second `-` are `usage`. Text over `LIMIT` is `invalid`. `--n-file -` reads standard input.
* `TextError` implements `Categorize`.

### Argument type assignments

| Command and argument | Type |
|---|---|
| `scree add TITLE` | `TitlePositional` |
| `scree edit --title` | `TitleFlag` |
| `scree add`, `edit`: `--description`, `--plan` | `TextArg` |
| `scree add --criterion`, `decision add --option` | `RepeatedText` |
| `scree release --handoff`, `check --evidence`, `decision answer --rationale` | `TextArg` |
| `scree decision answer [TEXT]` | `OptionalPositionalText` named `answer`, conflicting with `--accept` and `--option` |
| `scree abandon REASON`, `criteria add CRITERION`, `comment add BODY`, `comment edit BODY`, `decision add QUESTION` | `PositionalText` |
| `cairn comment add BODY` | `PositionalText`, limit 64 KiB |
| `cairn submit PATH`, `edit PATH` | `ByteSource` |

scree text limits are 1 MiB. All other arguments use plain `clap`, including `--lines` with its value parser, `--addresses` with its delimiter, argument groups on `reorder` and `move`, and `web`'s `args_conflicts_with_subcommands`.

### Shared flags

`belay_cli::global_args!("SCREE", human = "human")` generates `struct GlobalArgs` with `--db`, `--json`, `--text`, `--role`, `--author`, `--session` and a `values()` method. Without `human`, the three identity flags are absent. Role values are `agent` and the human name. Help text names each variable. `--project` stays in each tool.

### Pass criteria

1. Every command in both tables parses through the inventory definitions and has a record. A test compares record paths with the walked `clap` tree.
2. Parse cases cover, for every command, one accepted line and each conflict, requirement and group in today's definition, plus hyphen-leading values and `-`.
3. `scripts/check-inventory.sh` shows current binaries agree with every case. A `clap` rejection is recognized by `Usage:` on standard error.
4. The allowed differences are new `--<name>-file` flags, hyphen-leading values in `cairn comment add` and `scree release --handoff`, `--project none` in place of an empty value, and error wording.
5. Each definition works without a workaround, meaning tool-written parsing or an extra argument group that makes up for a belay type.

Report the result, with any workaround, before step 2.

## Step 2: build the crates and the sample

Build in this order. Each row is done when its tests pass.

### 1. `belay-core`

| File | API |
|---|---|
| `src/error.rs` | `enum Category { Failure, Usage, NotFound, Invalid, Refused, Conflict, Storage, Busy }` with `code()`, `exit()`, `http_status()`. `trait Categorize: std::error::Error { fn category(&self) -> Category; }`. `ErrorBody`, serialized `{"error":{"code","message"}}`, message with its cause chain |
| `src/exit.rs` | `EXIT_TABLE: &[ExitRow { code, names, meaning, advice }]`, 6 retired, 7 timeout |
| `src/report.rs` | `Status { Done, TimedOut, Findings }`, `Warning(String)`, `trait Report { fn status(&self) -> Status; fn warnings(&self) -> &[Warning]; }` |
| `src/render.rs` | `trait Render: Report { fn json(&self) -> serde_json::Result<String>; fn text(&self, s: &Style) -> String; fn raw(&self) -> Option<&[u8]>; }`, no defaults |
| `src/identity.rs` | `ToolInfo { name, env_prefix, human_role: Option<&str>, version }`. `Env { vars, stdin_tty, stdout_tty, stderr_tty }` with `get()` treating empty as unset. `IdentityFlags { role, author, session }`. `resolve(tool, flags, env, claude_fallback: bool) -> Result<Option<Caller>, ResolveError>`. `Caller { role, role_label, role_reason, author, session, session_explicit }` |
| `src/format.rs` | `decide(json, text, tool, env, is_tty) -> Result<(Format, FormatReason), ResolveError>` |
| `src/progress.rs` | `trait Progress: Send + Sync { fn report(&self, done: u64, total: Option<u64>, message: &str); }`, `NoProgress` |
| `src/diagnostics.rs` | `Diagnostics { role, format, database, scope, server, tool_fields }`, each shared part optional; implements `Render`, `Serialize` |
| `tests/contract.rs` | Exit table, role rule, and the six format cases in the design's table |

### 2. `belay-macros`

Add `src/report.rs`: `#[derive(Report)]` accepts only `#[report(done)]`. Add its build-failure case.

### 3. `belay-cli`

```rust
pub trait Parsed: clap::Parser { fn globals(&self) -> Globals; }
impl Cli {
    /// Prints help, version or the parse error itself and returns the exit code.
    pub fn parse<A: Parsed>(tool: &'static ToolInfo, args: Vec<OsString>, env: Env)
        -> Result<(Cli, A), ExitCode>;
    pub fn caller(&self) -> Option<&Caller>;
    pub fn cwd(&self) -> Result<PathBuf, CliError>;
    pub fn emit<T: Render>(&self, value: &T);          // print now, e.g. before `serve` blocks
    pub fn warn(&self, warning: &Warning);             // for a call that is about to fail
    pub fn finish<T: Render, E: Categorize>(self, r: Result<T, E>) -> ExitCode;
    pub fn help_as_usage(self, cmd: clap::Command) -> ExitCode;  // bare `scree`, exit 2
}
pub fn env_from_process() -> Env;
pub unsafe fn clear_empty_vars(prefix: &str);          // first line of main
pub fn run_async<F: Future>(f: F) -> F::Output;
```

* `finish` takes warnings from the result only, which removes the second source in the earlier draft.
* Parse errors read `--json` and `--text` from raw arguments before `--`.
* A closed output pipe ends quietly.
* On interrupt `run_async` drops the future, then ends by the signal (`signal_hook::low_level::emulate_default_handler`).

| File | Change |
|---|---|
| `src/parse.rs`, `src/output.rs`, `src/run_async.rs` | Create |
| `lints/clippy.toml` | Create. `std::process::exit`, `clap::Parser::parse`, `std::env::{var, var_os, vars, vars_os, current_dir}`, `std::io::{stdin, stdout, stderr}`, `print!`, `println!`, `eprint!`, `eprintln!` |
| `tests/parse.rs`, `tests/output.rs`, `tests/text.rs`, `tests/no_identity.rs`, `tests/interrupt.rs` | Create. Text cases include backticks, `$()`, both quote types, nested fences, CRLF, invalid UTF-8, limit, two `-` |
| `scripts/check-lints.sh` | Create. Adds each listed call to a temporary copy of the sample and expects clippy to fail |

### 4. `belay-sqlite`

```rust
pub struct Database { pub migrations: &'static [&'static str],
                      pub setup: fn(&Connection) -> rusqlite::Result<()> }
pub fn resolve_path(tool: &ToolInfo, flag: Option<&Path>, env: &Env) -> Result<PathBuf, Error>;
impl Database {
    pub fn open(&self, path: &Path) -> Result<Connection, Error>;
    pub fn open_read_only(&self, path: &Path) -> Result<Connection, Error>;
    pub fn schema_version(conn: &Connection) -> Result<u32, Error>;
}
pub fn write<T, E: From<Error>>(conn: &mut Connection,
    f: impl FnOnce(&Transaction) -> Result<T, E>) -> Result<T, E>;
```

* `open` runs these steps in order:
  1. Create the directory.
  2. Set the 5 second busy timeout.
  3. Refuse a newer version before any write.
  4. Run `setup`, then enable WAL.
  5. If the database is behind, lock `<db>.migrate.lock`, set `foreign_keys` off and run `to_latest`, with `foreign_key_check()` on the last step.
  6. Set `foreign_keys` on.
* A database that already has a foreign key violation fails to upgrade and is left unchanged.
* Errors: locked or busy is `Busy`, everything else including a newer schema is `Storage`.
* Files: `src/lib.rs`, `src/migrate.rs`, `tests/migrate.rs`, `tests/fixtures/cairn_v1.sql` to `cairn_v4.sql` (copied from `cairn/src/db.rs`).
* Tests: fresh database; upgrade from every version; cairn 3 to 4 keeps a row in every child table; newer version refused with the file unchanged; a violation rolls back, and two processes upgrade a step that cannot run twice.

### 5. `belay-git`, `belay-discovery`

| Crate | Content |
|---|---|
| `belay-git` | `enum Scope { None, Checkout { root }, Worktree { root, worktree } }`, `detect(dir)`, canonical paths. Start from `scree/src/scope.rs::detect`, treating a submodule as its own project. `head` and `resolve_commit` stay in scree. Tests: submodule, bare, separate git directory with and without `core.worktree`, linked worktree of each, linked worktree of a submodule, symlinked path |
| `belay-discovery` | Start from `cairn/src/control.rs`. `Status<T> { version: Option<String>, pid: Option<u32>, #[serde(flatten)] app: T }`, `Claim::acquire(db)`, `claim.serve(status)` (async), `query::<T>(db) -> Result<Option<Status<T>>, Error>` (blocking). Limits: request 64 bytes, reply 4096, 2 seconds. Tests: second claim refused, stale socket replaced, other file left alone, oversized and stalled peers, a reply without `version` and `pid`, and an old `Status` type reading a new reply |

### 6. `belay-skill`

* `Skill { tool, description, template, slots, command, specs, advice }`, `generate() -> String`, `check(path) -> SkillCheck` (status `Findings` when different or missing).
* Header: `name`, `description`, `<name>_version`, `hash` over the body, as both tools write today.
* Reference: global flags, each shown command with usage, help, values, defaults and variables, then the exit table with advice. Each command's record decides whether it is shown.
* Template: single pass `{{slot}}`. An unknown or unused slot is an error. A built-in `input` slot holds the heredoc form and the file flag advice.
* `testing::assert_prose_parses(&Skill)`: every `<name> ...` line in fences, indented blocks and heredoc openers parses. Finding none fails.
* Files: `src/lib.rs`, `src/reference.rs`, `src/template.rs`, `src/testing.rs`, `tests/skill.rs`.

### 7. `belay-test`

```rust
pub struct Binary<'a> { pub path: &'a Path, pub tool: &'a ToolInfo,
                        pub ok: &'a [&'a str],        // succeeds on an empty database, e.g. ["list"]
                        pub bad: &'a [&'a str] }      // a parse error
pub fn check_binary(b: Binary);
pub fn assert_error(out: &std::process::Output, category: Category);
pub fn assert_status(out: &std::process::Output, status: Status);
```

`check_binary` clears inherited variables, points `HOME`, `XDG_DATA_HOME` and `<APP>_DB` into a temporary directory, and checks: parse error shape and exit 2; each marker gives JSON; `--json`, `--text` and `<APP>_FORMAT`, and `skill --check` on a stale and a current file. Streams are pipes. Terminal cases are covered by the core table tests.

### 8. Packaging and repository

| File | Content |
|---|---|
| `nix/mk-tool.nix` | `mkTool { pkgs, craneLib, src, pname, commonArgs ? {}, clippyExtraArgs ? "--all-targets -- -D warnings", nextestExtraArgs ? "", nativeCheckInputs ? [], extraChecks ? {} }` giving `package`, `skill` (generate, then `--check`) and `checks`. Asset variables go in `commonArgs`; scree's `test-routes` and `git` go in the extra arguments; module and mod checks go in `extraChecks` |
| `nix/mk-service-module.nix` | `mkServiceModule { self, optionName, pname, subcommand, defaultPort, description, logName, path ? (pkgs: []) }`. Options `enable`, `package`, `port`, `extraArgs`. Sets `<APP>_DB`. launchd: `RunAtLoad`, `KeepAlive`, logs `~/Library/Logs/<logName>.log` and `.err.log`. systemd: `Restart=always`, `WantedBy=default.target`. A non-empty `path` is put on `PATH` before the system directories. Must reproduce `services.scree-web` (7733, git on PATH, 5 second restart) and `services.cairn` (7878) |
| `nix/checks/service-module.nix` | Evaluate both examples for Linux and Darwin and assert the rendered fields |
| `.github/workflows/rust-ci.yml`, `rust-audit.yml`, `rust-release.yml` | Reusable, from the tools' current workflows. Release takes `binary` and optional `env-command`. Only the Cachix token is passed |
| `.github/workflows/ci.yml`, `audit.yml` | belay's own, calling the reusable ones |
| `scripts/check-core-deps.sh` | Fails if `cargo tree -p belay-core -e normal` lists `clap`, `axum`, `rmcp` or `tokio`. `--self-test` adds a violation in a temporary copy and expects failure |
| `README.md`, `LICENSE`, `AGENTS.md`, `CLAUDE.md`, `release.toml`, `docs/contract.md`, `docs/adopting.md`, `docs/adr/0001-adopt-a-shared-library.md` | Create. One version, tag `v{{version}}`, `publish = false` |

### 9. Sample tool

`examples/sample/` is its own workspace with one read command and one write command, using every crate: `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/logic.rs`, `skill/template.md`, `skill/purpose.md`, `tests/contract.rs`, `flake.nix`, `flake.lock`, `clippy.toml`. During step 2 it uses path dependencies. `tests/contract.rs` runs `check_binary`, one real conflict, one refusal and one timeout.

## Step 3: publish, prove, tag

Each outward action needs your go-ahead at the time.

1. Settle decision 5, then create `jeffutter/belay` on GitHub, public, and push `main`.
2. In a second commit, point the sample at the pushed revision by git URL and update its lock files.
3. Show the sample builds with `nix build`, with plain `cargo build --locked`, and in CI on Linux and macOS.
4. Ask which missing parity features have caused trouble (design, Open Questions).
5. Tag `v0.1.0` and push the tag.

## Verification

| Check | Command |
|---|---|
| Everything in Nix | `nix flake check` at the root and in `examples/sample` |
| Tests | `cargo nextest run` in both workspaces |
| Lints | `cargo clippy --all-targets -- -D warnings`, then `scripts/check-lints.sh` |
| Core dependencies | `scripts/check-core-deps.sh` and `--self-test` |
| Drop test | `cargo nextest run -p belay-cli inventory`, `scripts/check-inventory.sh` |
| macOS | The CI matrix, or `nix flake check` on the Mac before publishing |

Phase 1 is done when step 1 passed before step 2 started, every check passes on Linux and macOS, and the sample builds from the git dependency.

## Review findings covered

| Finding | Where |
|---|---|
| B5 shared API | Step 2 signatures |
| B6 records | Step 1 record tables |
| M9 output before blocking, help exit 2, warnings | `emit`, `help_as_usage`, `finish` |
| M11 missing tests (phase 1 part) | Crate test lists |
| M13 `mkTool` and service arguments | Step 2, packaging |
| M14 crate rules | Decision 3. Tools depend on `belay-core` directly, and there is no `belay` crate |
| M15 sample order | Step 2 part 9, step 3 |
| M16 `check_binary` | Step 2 part 7 |
| B8, M7, M10, M17 | Phases 2 to 4 |
