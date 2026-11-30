# belay phase 1 plan: build belay

* **Status:** Reviewed, ready for step 1. The last round of step 1 fixes has not been re-reviewed
* **Date:** 2026-11-30
* **Design:** [belay-design.md](belay-design.md). Departures from it and open choices are listed under "Decisions".
* **Written against:** scree v0.7.0, cairn v0.3.0, `rusqlite_migration` 2.9.0 source

Paths are relative to the belay repository, today `~/src/human-ai-cli`. Paths that start with `scree/` or `cairn/` are in those repositories at the revisions above. scree, cairn and home-manager stay as they are in this phase.

## Scope

Phase 1 creates belay, a Rust library for the parts that scree (a ticket tracker) and cairn (a review tool) should share. Step 1, the drop test, expresses every command of both tools with belay's types and stops the project for a decision if one needs a workaround. Step 2 builds the crates and a sample tool. Step 3 publishes and tags the library. Porting the tools is out of scope. The phase is done when the conditions under "Verification" hold.

**Phase 0:** the design's Phase 0 is unfinished. cairn v0.3.0 does not refuse a newer database, and baseline captures exist for one machine. It does not block this phase (decision 6) and must be done before any port.

## Risks

The design's "Alternatives Considered" applies. The risks specific to this phase:

| Risk | Mitigation |
|---|---|
| The drop test fails | Stop before step 2 and report. The design's default is to drop the library |
| `rusqlite_migration` fails the foreign key test | Keep belay's own migration code, as the design allows |
| Publishing exposes private documents, which cannot be undone | Decision 5, and your go-ahead before the push |
| An ignored document is lost | Git keeps no history or copy of these files, so back them up outside git |

## Decisions

| # | Question | Answer | Rejected option | Needed by |
|---|---|---|---|---|
| 1 | How are the raw bytes of `cairn submit -` and `edit -` read when the lint list bans standard input in a tool? | belay-cli gains `ByteSource`: no trimming or UTF-8 check, a limit set by the tool (cairn: 100 MiB), terminal input and a second `-` refused. The terminal refusal is new behavior. Decided 2026-11-30 | A lint exception in cairn, which leaves input rules per tool | Step 1 |
| 2 | What do `list`, `graph`, `streams`, `next` and `decisions` record, since they sweep closed worktrees? | `writes`, so a later MCP adapter does not treat them as read-only. Decided 2026-11-30 | `reads`, which hides the write. A third value, which changes the design's fields. Moving the sweep, which changes scree | Step 1 |
| 3 | May crates use dependencies outside the design's crate table? | `belay-skill` uses `sha2` for the body hash, `belay-cli` uses `signal-hook` to end by the interrupt signal, and `belay-discovery` uses `serde` and `serde_json` for replies. Decided 2026-11-30 | Writing these by hand | Step 2 |
| 4 | How are empty variables handled when `clap` rejects some of them? | belay-core reads shared variables itself. An `unsafe` call, first in `main` before any thread starts, removes empty `<APP>_*` variables. `CAIRN_PROJECT=""` then detects a project where today it disables detection, so the change is added to the Migration table in the design. `CAIRN_PROJECT=none` disables detection. Decided 2026-11-30 | Reading tool variables from `Env`, which loses `clap`'s help and validation | Step 1 |
| 5 | What becomes public? | Code and public documents only. `docs/designs/`, the review reports and the review drafts stay in this folder, ignored by git. Remove them from history at the end, before publishing (step 3). Nothing before step 3 waits for this. Decided 2026-11-30 | Push `main` as is. A private repository or a local branch for the documents | Step 3 |
| 6 | May this phase start before Phase 0 is done? | Yes, every step. Phase 0 must be done before any port. Phase 1 code does not open the real databases. This departs from the design's phase order. Decided 2026-11-30 | Wait for Phase 0 before step 1, or before step 2 | Step 1 |
| 7 | Which revisions does step 1 cover? | scree v0.7.0 and cairn v0.3.0, as in the tables. Decided 2026-11-30 | Stay on the older revisions, against the design's "current" | Step 1 |
| 8 | May exactly one of `reads`, `writes` and `local` be required? The design lists writing and local as separate fields | Yes. Decided 2026-11-30 | Independent flags | Step 1 |
| 9 | Does a database with an existing foreign key violation fail to upgrade? | Yes, unchanged on disk. Add this to the Migration table in the design and run `PRAGMA foreign_key_check` on both machines in the design's Phase 2. Decided 2026-11-30 | Upgrade and keep the violation | Step 2 |
| 10 | May steps 2 and 3 be detailed after the drop test? | Yes. This plan is ready for step 1 only. Write and review a step 2 and 3 plan after the gate passes. Decided 2026-11-30 | Define everything now | Step 1 |
| 11 | cairn 0.3.0 accepts an empty `--db`, `submit PATH` and `edit PATH` at parse and belay rejects them. Is that allowed? | Yes. The rejection is sane behavior, and callers of cairn are updated. Criterion 4 gains `empty-path`, and the change is added to the Migration table in the design. Decided 2026-11-30 | belay accepts empty values, wholly or for `ByteSource` only. Drop the library | Step 1 |

## Facts checked for this plan

| Fact | Evidence |
|---|---|
| `rusqlite_migration` 2.9.0 needs `rusqlite ^0.43.0`, which both tools use | crates.io dependency list, both `Cargo.toml` files |
| `rusqlite_migration` runs all pending steps in one transaction, and `M::foreign_key_check()` checks before commit | `rusqlite_migration` `src/lib.rs` (`goto_up`), `src/fk_check.rs` |
| `rusqlite_migration` reads `user_version` before its transaction, which uses the connection's behavior (default: deferred) | `rusqlite_migration` `src/lib.rs` (`goto`, `to_latest`) |
| `rusqlite_migration` refuses a newer database with `DatabaseTooFarAhead` | `rusqlite_migration` `src/lib.rs` |
| `rusqlite_migration` requires Rust 1.89 | `rusqlite_migration` `Cargo.toml` |
| scree migrations are SQL files, and 008 calls the Rust function `uuid_v7`. cairn's are SQL constants | `scree/src/db.rs`, `cairn/src/db.rs` |
| `decision answer` is the only scree command limited to one role as a whole. Some ticket actions also refuse an agent. cairn's command logic has no role check | `require_human` in `scree/src/decision.rs`, role comparisons in `scree/src/ticket.rs`, search of `cairn/src` |
| scree sweeps automatically in `tui`, `list`, `graph`, `streams`, `next`, `add`, `start`, `done` and `decisions` | `sweep_auto` calls in `scree/src/lib.rs` |
| `cairn submit` and `edit` read raw bytes, up to 100 MiB from standard input | `read_input` in `cairn/src/lib.rs`, `cairn/src/limits.rs` |
| scree's skill omits `skill`, `project`, `sweep`, `archive`, `unarchive`. cairn's omits `serve`, `skill` | `OMITTED` in each `src/skill.rs` |
| `scree` clears empty `SCREE_*` variables at startup. cairn does not | each `src/main.rs` |

The source of `rusqlite_migration` indicates that it supports the foreign key check the design requires. Step 2 tests it.

## Step 1: express every command

This step is the drop test. Stop for a decision if it fails.

### Files

| File | Change |
|---|---|
| `.gitignore` | Create. `target/`, `result`, `/*_report*.md`, `/concepts_brief.md`, `/design_draft.md`, `/review-archive/` |
| `Cargo.toml`, `Cargo.lock`, `flake.nix`, `flake.lock`, `.envrc` | Create. Workspace of `belay-core`, `belay-macros`, `belay-cli` (others join in step 2), edition 2024, `rust-version = "1.89"`, version `0.1.0`, MIT. Dev shell with stable Rust, nextest, clippy, rustfmt and `jq` |
| `crates/belay-core/Cargo.toml`, `src/lib.rs`, `src/spec.rs`, `src/error.rs`, `src/identity.rs` | Create. Command records. `error.rs` is defined under "Records". `identity.rs` holds only `ToolInfo`, `Role` and `IdentityFlags`. Step 2 adds resolution |
| Dependencies | `belay-core`: `belay-macros`, `serde` 1 (`derive`), `serde_json` 1, `thiserror` 2. `belay-macros`: `syn` 2, `quote` 1, `proc-macro2` 1, and for tests `trybuild` 1, `belay-core`, `clap` 4.6. `belay-cli`: `belay-core`, `clap` 4.6 (`derive`, `env`), `thiserror` 2, and for tests `serde`, `serde_json` |
| `crates/belay-macros/Cargo.toml`, `src/lib.rs`, `src/specs.rs` | Create. `Specs` derive |
| `crates/belay-macros/tests/ui.rs`, `tests/ui/*.rs`, `*.stderr` | Create. Missing record, unsupported naming |
| `crates/belay-cli/Cargo.toml`, `src/lib.rs`, `src/text.rs`, `src/global.rs` | Create. Text types, `ByteSource`, `global_args!` |
| `crates/belay-cli/tests/inventory/main.rs`, `scree.rs`, `cairn.rs`, `cases.json` | Create. Both command trees and parse cases |
| `crates/belay-cli/examples/inventory.rs` | Create. Includes the two tree files. Takes a tool name and arguments, and prints that tree's help |
| `crates/belay-cli/tests/text.rs` | Create. See "Text tests" |
| `scripts/check-inventory.sh` | Create. Runs the same cases against `scree` and `cairn` binaries built from the revisions above |

The inventory (`tests/inventory/` and `scripts/check-inventory.sh`) is a copy of both command trees. Delete it once both tools are ported.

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

`error.rs` defines these in step 1. `Category` has `code() -> &'static str`, `exit() -> u8` and `http_status() -> u16`:

| Category | Code | Exit | HTTP |
|---|---|---|---|
| `Failure` | `failure` | 1 | 500 |
| `Usage` | `usage` | 2 | 400 |
| `NotFound` | `not_found` | 3 | 404 |
| `Invalid` | `invalid` | 4 | 422 |
| `Refused` | `refused` | 4 | 422 |
| `Conflict` | `conflict` | 5 | 409 |
| `Storage` | `storage` | 8 | 500 |
| `Busy` | `busy` | 8 | 503 |

`trait Categorize: std::error::Error { fn category(&self) -> Category; }`. `ErrorBody { code: &'static str, message: String }` serializes as `{"error":{"code","message"}}`, with the cause chain in the message. `ToolInfo { name: &'static str, env_prefix: &'static str, human_role: Option<&'static str>, version: &'static str }`.

```rust
pub enum Role { Agent, Human }                 // belay-core identity.rs
pub struct IdentityFlags { pub role: Option<Role>, pub author: Option<String>, pub session: Option<String> }
pub struct Globals { pub db: Option<PathBuf>, pub json: bool, pub text: bool,
                     pub identity: Option<IdentityFlags> }   // belay-cli global.rs
```

| Field | Meaning |
|---|---|
| `mcp` | A later adapter may offer the command over MCP. Off unless stated |
| `roles` | Which roles may run it. The record describes the rule and the command logic enforces it |
| `needs_dir` | The command uses the caller's directory |
| `writes` | The command changes the database or the caller's files |
| `in_skill` | The generated skill shows it |
| `local` | The command runs on the caller's own machine as a process, such as a server, a terminal interface or skill output. It may also write |

A record with neither `writes` nor `local` is a `reads` command.

Attribute keys: exactly one of `reads`, `writes`, `local`; optionally `mcp`, `needs_dir`, `human_only`, `agent_only`, `hidden_from_skill`. A variant whose only field is a subcommand takes no record, or `hidden_from_skill` to hide the group. A variant with its own flags and an optional subcommand, such as `web`, has a record on itself and on each child. In both tables `dir` is `needs_dir` and `hidden` is `hidden_from_skill`. Names follow `clap` kebab case or `#[command(name = "...")]`. `rename_all`, flattened subcommands and name aliases are build errors. `#[command(subcommand)]` is accepted on a variant and on its field. `hidden_from_skill` on a group sets `in_skill` false on its children.

scree:

| Commands | Record |
|---|---|
| `show`, `web status` | reads |
| `export` | reads, dir |
| `edit`, `ready`, `draft`, `reorder`, `release`, `abandon`, `reopen`, `criteria add`, `criteria rm`, `check`, `uncheck`, `dep add`, `dep rm`, `comment add`, `comment rm`, `comment edit`, `decision add` | writes |
| `add`, `list`, `graph`, `streams`, `start`, `next`, `move`, `done`, `link`, `decisions`, `decision link`, `decision unlink`, `decision supersede`, `import` | writes, dir |
| `decision answer` | writes, dir, human_only |
| `project relink`, `sweep` | writes, dir, hidden (`project` hidden as a group) |
| `archive`, `unarchive` | writes, hidden |
| `tui` | local, dir |
| `web` | local |
| `skill` | local, dir, hidden |

cairn:

| Commands | Record |
|---|---|
| `view`, `status`, `outline`, `embeds` | reads |
| `list`, `comment list` | reads, dir |
| `get`, `submit`, `edit` | writes, dir |
| `comment add`, `comment resolve`, `comment reopen`, `delete` | writes |
| `serve` | local, hidden |
| `skill` | local, dir, hidden |

No command is offered over MCP.

### Text types

```rust
pub trait TextName { const NAME: &'static str; const VALUE_NAME: &'static str;
                     const HELP: &'static str; const LIMIT: u64; }
text_name!(Description, "description", "DESCRIPTION", "Description text", MIB);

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
ByteSource                // positional PATH, `-` is standard input
//   resolve(self, &mut Input, limit) -> Result<Source, TextError>
pub enum Source { Stdin(Vec<u8>), Path(PathBuf) }
pub enum TextError { Terminal, SecondStdin, Empty, NotUtf8, TooLong, Io(std::io::Error) }
// Category: NotUtf8 and TooLong are `invalid`. The rest are `usage`.
```

* Each type implements `clap::Args` and `FromArgMatches` by hand. Each registers an argument group whose id is `N::NAME`. A sibling argument refers to that id, as in `conflicts_with = "answer"`. Argument ids are `<name>_inline` and `<name>_file`. A name must not equal a shared flag id (`db`, `json`, `text`, `role`, `author`, `session`).
* `RepeatedText` orders values by argument index across both flags.
* Rules: UTF-8; strip one trailing `\n` or `\r\n` from standard input or a file; empty standard input or file is `usage`; empty inline reaches the caller. Terminal standard input and a second `-` are `usage`. Text over `LIMIT` is `invalid`. The limit applies to every source, after the newline is stripped. `--n-file -` reads standard input.
* `TextError` implements `Categorize`.
* The rules above on UTF-8, newlines and empty input apply to the text types only. Every text form accepts values that start with a hyphen.
* `ByteSource` returns standard input unchanged, empty included, up to `limit`. The tool reads files and directories.
* Names: `title`, `description`, `plan`, `criterion`, `option`, `handoff`, `evidence`, `rationale`, `answer`, `reason`, `question` and `body`. A file flag is `--<name>-file`.
* `VALUE_NAME` is the name in upper case, except `answer`, which keeps `TEXT`.
* `clap` settings: the `RepeatedText` group allows multiple values. The `PositionalText` and `TitlePositional` groups are required and the others are not. `ByteSource` is a required argument with id `path`, value name `PATH`, help "File, directory (html Bundle) or `-` for stdin" and no group.

### Text tests

`tests/text.rs` covers each type with `Input::from_reader`: backticks, `$()`, both quote types, nested fences, one stripped `\n` or `\r\n`, invalid UTF-8, text at and over the limit from each source, empty standard input and file, empty inline, terminal input, a second `-`, order across repeated flags, raw `ByteSource` bytes and the expected `TextError` for each failure. It also rejects a text name equal to a shared flag id.

### Argument type assignments

| Command and argument | Type |
|---|---|
| `scree add TITLE` | `TitlePositional` |
| `scree edit --title` | `TitleFlag` |
| `scree add`, `edit`: `--description`, `--plan` | `TextArg` |
| `scree add --criterion`, `decision add --option` | `RepeatedText` |
| `scree release --handoff`, `check --evidence`, `decision answer --rationale` | `TextArg` |
| `scree decision answer [TEXT]` | `OptionalPositionalText` named `answer`, conflicting with `--accept` and `--option` |
| `scree abandon REASON` (`reason`), `criteria add CRITERION` (`criterion`), `comment add BODY` and `comment edit BODY` (`body`), `decision add QUESTION` (`question`) | `PositionalText` |
| `cairn comment add BODY` (`body`) | `PositionalText`, limit 64 KiB |
| `cairn submit PATH`, `edit PATH` | `ByteSource` |

`scree export ID... | --all` and `import FILE` use plain `clap`.

scree text limits are 1 MiB. All other arguments use plain `clap`, including `--lines` with its value parser, `--addresses` with its delimiter, argument groups on `reorder` and `move`, and `web`'s `args_conflicts_with_subcommands`.

### Shared flags

`belay_cli::global_args!("SCREE", human = "human")` generates `struct GlobalArgs` with `--db`, `--json`, `--text`, `--role`, `--author`, `--session` and `values() -> Globals`. Each shared flag is `global`, and `--json` conflicts with `--text`. `--role` parses to `Role` and has no default. Without `human`, the three identity flags are absent. Role values are `agent` and the human name. Help text names each variable. `--project` stays in each tool.

### Cases

`cases.json` is a list of `{ "tool", "argv", "expect": "accept" | "reject", "error": null | "<clap ErrorKind>", "differs": null | "<key>" }`. The Rust inventory test and the script both read it. A reject case states its `error`, and the Rust test asserts that kind. Help and version results count as accepted. `differs` takes only a key from criterion 4, and `expect` then gives the new behavior. Both runs clear every `SCREE_*` and `CAIRN_*` variable.

`scripts/check-inventory.sh SCREE_BIN CAIRN_BIN` first checks that each binary reports the pinned version. Each case runs with a cleared environment, `SCREE_NO_SWEEP=1`, a temporary `HOME`, database and working directory outside any repository, closed standard input and a 5 second timeout. Lines that start a server pass port 0, and `comment list --wait` passes `--timeout 1`. A line is rejected when the exit code is 2 and the output contains `For more information, try`. Exit 101, 126, 127 and death by a signal fail the script. Anything else, a timeout included, is accepted. Cases with `differs` are reported and not compared.

The script also builds the `inventory` example, walks `--help` of each binary and of each inventory tree, and compares command names, long flags, positionals, value names, defaults and possible values.

### Pass criteria

1. Every command in both tables parses through the inventory definitions and has a record. A test compares record paths with the walked `clap` tree, and fails if a recorded command has no accept case.
2. Parse cases cover, for every command, one accepted line and each conflict, requirement and group in the pinned definition. They include hyphen-leading values, `-`, repeated arguments and an invalid value for each value parser, range, enum and numeric argument. The inventory test also asserts parsed values for hyphen-leading, `-` and repeated arguments.
3. The script reports no mismatch in cases without `differs`, and no help difference outside the list in criterion 4.
4. The only allowed differences, by key:

| Key | Difference |
|---|---|
| `file-flag` | New `--<name>-file` flags, and positionals with a file flag shown as optional |
| `hyphen` | Hyphen-leading values in `cairn comment add` and `scree release --handoff` |
| `project-none` | `--project none` in place of an empty value |
| `json-text` | `--json` with `--text` is rejected by `clap` in cairn too |
| `role-default` | cairn's `--role` loses its `agent` default |
| `terminal` | Terminal input is refused |
| `empty-stdin` | Empty standard input is `usage` |
| `empty-path` | An empty `--db`, `submit PATH` or `edit PATH` is rejected by `clap` in cairn |
| `wording` | Error wording |

5. Each definition works without a workaround: tool-written parsing, an extra argument group that makes up for a belay type, or a record field or attribute added for one command.
6. `tests/text.rs` passes.

If any criterion fails, stop and report before step 2. The decision may be to drop the library (design, "Risks and Mitigations").

## Open before step 2

The sections below are an outline. The step 2 and 3 plan must settle:

* Types, fields and signatures of the core, CLI, SQLite, discovery and skill interfaces, including the exit table text, warning output and signals. Whether servers use `run_async`
* The sample's commands, schema and the cause of its conflict, refusal and timeout. Its source root in Nix, and a CI job for it
* Database file name, behavior without `HOME`, read-only opening and the migration lock timeout
* Discovery: a bind step separate from answering, the lock file and mode, and the second-claim message
* Skill layout, header spacing, slots including `reference`, and unreadable files in `check`
* `mkTool` build defaults and mod packages. `mkServiceModule` restart delay, `PATH` tails, `ExecStart` form and platform assertion
* Root flake outputs and checks, dependencies for step 2, workflow inputs and document contents
* A file list for every crate, with test cases and expected results
* A format check that can fail with piped streams, and what each packaging check expects
* Exact commands, excluded paths and a check before the first public push
* How the sample exercises discovery, async commands, `mkTool` and the reusable workflows, and how it is still tested against current library code after it moves to the git pin
* Whether a check catches a tool's lint list drifting from belay's

## Step 2: build the crates and the sample

Build in this order. Each numbered part is done when its tests pass.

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

* `finish` takes warnings from the result. `warn` is only for a call that is about to fail.
* `env_from_process` skips variables that are not UTF-8.
* Parse errors read `--json` and `--text` from raw arguments before `--`.
* A closed output pipe ends quietly.
* On interrupt `run_async` drops the future, then ends by the signal (`signal_hook::low_level::emulate_default_handler`).

| File | Change |
|---|---|
| `src/parse.rs`, `src/output.rs`, `src/run_async.rs` | Create |
| `lints/clippy.toml` | Create. `std::process::exit`, `clap::Parser::{parse, try_parse, parse_from}`, `clap::Error::exit`, `std::env::{args_os, var, var_os, vars, vars_os, current_dir}`, `std::io::{stdin, stdout, stderr}`, `print!`, `println!`, `eprint!`, `eprintln!` |
| `tests/parse.rs`, `tests/output.rs`, `tests/no_identity.rs`, `tests/interrupt.rs` | Create |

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
* scree's `setup` registers `uuid_v7`, so the re-exported `rusqlite` enables `functions`. A test migrates with a registered function.
* Errors: locked or busy is `Busy`, everything else including a newer schema is `Storage`.
* Files: `src/lib.rs`, `src/migrate.rs`, `tests/migrate.rs`, `tests/fixtures/cairn_v1.sql` to `cairn_v4.sql` (copied from `cairn/src/db.rs`).
* Tests: fresh database; upgrade from every version; cairn 3 to 4 keeps a row in every child table; newer version refused with the file unchanged; a violation rolls back; two processes upgrade at once, both succeed and the step runs once.

### 5. `belay-git`, `belay-discovery`

| Crate | Content |
|---|---|
| `belay-git` | `enum Scope { None, Checkout { root }, Worktree { root, worktree } }`, `detect(dir) -> Result<Scope, Error>`, canonical paths. Start from `scree/src/scope.rs::detect`, treating a submodule as its own project, which removes its superproject check. `head` and `resolve_commit` stay in scree. Tests: submodule, bare, separate git directory with and without `core.worktree`, linked worktree of each, linked worktree of a submodule, symlinked path |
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

`examples/sample/` is its own workspace with one read command and one write command, using every crate: `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/logic.rs`, `skill/template.md`, `skill/purpose.md`, `tests/contract.rs`, `flake.nix`, `flake.lock`, `clippy.toml`. During step 2 it uses path dependencies. `tests/contract.rs` runs `check_binary`, one real conflict, one refusal and one timeout. This part also creates `scripts/check-lints.sh`, which adds each listed call to a temporary copy of the sample and expects clippy to fail.

## Step 3: publish, prove, tag

Each outward action needs your go-ahead at the time.

Before item 1, remove the documents from history. This rewrites every commit, so it needs your go-ahead, and commit links recorded in scree stop matching.

* Copy `docs/designs/`, `review-archive/` and the root reports and drafts to a folder outside the repository.
* Run `nix run nixpkgs#git-filter-repo -- --force --invert-paths --path docs/designs --path review-archive --path concepts_brief.md --path design_draft.md --path-regex '^[^/]*_report[^/]*\.md$'`. It also removes the tracked files from disk.
* Copy the files back, add `/docs/designs/` to `.gitignore`, and commit.

1. Check that no commit holds a file that decision 5 excludes and that no public file links to one. Then create `jeffutter/belay` on GitHub, public, and push `main`.
2. In a second commit, point the sample at the pushed revision by git URL and update its lock files.
3. Show the sample builds with `nix build`, with plain `cargo build --locked`, and in CI on Linux and macOS.
4. Ask the author which missing parity features have caused trouble (design, Open Questions). An answer can add to the first release and does not block it.
5. Tag `v0.1.0` and push the tag.

## Verification

| Check | Command |
|---|---|
| Everything in Nix | `nix flake check` at the root and in `examples/sample` |
| Tests | `cargo nextest run` in both workspaces |
| Lints | `cargo clippy --all-targets -- -D warnings`, then `scripts/check-lints.sh` |
| Core dependencies | `scripts/check-core-deps.sh` and `--self-test` |
| Drop test | `cargo nextest run -p belay-cli --test inventory --test text` with `SCREE_*` and `CAIRN_*` cleared, then `scripts/check-inventory.sh SCREE_BIN CAIRN_BIN` |
| macOS | The CI matrix, or `nix flake check` on the Mac before publishing |

Phase 1 is done when step 1 passed before step 2 started, every check passes on Linux and macOS, and the sample builds from the git dependency.

## Review findings covered

Finding ids are defined in the implementation readiness report and listed by phase in the plan notes. Both stay local (decision 5).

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
