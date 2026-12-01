# belay phase 1 plan, steps 2 and 3

* **Status:** Approved by the author on 2026-11-30, at `6a9f7c2` (scree BEL-11, decision D-2). Reviewed twice for implementation readiness; the fixes for the second review have not been re-reviewed
* **Date:** 2026-11-30
* **Design:** [belay-design.md](belay-design.md)
* **Phase 1 plan:** [belay-phase-1-plan.md](belay-phase-1-plan.md). This document replaces its sections "Open before step 2", "Step 2", "Step 3" and "Verification". Its decisions 1 to 11 are settled and still apply
* **Written against:** belay `c0cc7ac`, scree v0.7.0 (`3f6d328`), cairn v0.3.0 (`3968fd8`), `rusqlite_migration` 2.9.0, `signal-hook` 0.4.6, `rustix` 1.1.6, `rustix-openpty` 0.2.0, `clap` 4.6.10, `rusqlite` 0.43.0

Paths are relative to the belay repository, today `~/src/human-ai-cli`. Paths that start with `scree/` or `cairn/` are in those repositories at the revisions above. This phase changes neither tool, nor home-manager.

Tickets named here (scree, project BEL):

| Ticket | Subject |
|---|---|
| BEL-1 | Remove the private documents from git history |
| BEL-10 | The drop test of step 1 |
| BEL-19 | belay-test (part 8) |
| BEL-24 | Verify phase 1 on Linux and macOS |
| BEL-25 | Publish `jeffutter/belay` |
| BEL-26 | Prove the sample builds from the git dependency |
| BEL-27 | Tag `v0.1.0` (the parity question is decision D-6) |
| BEL-29 | `--<name>-file` help repeated the stdin sentence. Done in `c0cc7ac` |
| BEL-30 | Update cairn callers that can pass an empty `--db` or path (phase 1 decision 11). Not part of this phase |
| BEL-31 | Apply decisions D-3 to D-5 on cairn differences the drop test does not compare: non-UTF-8 `--db` and paths are accepted, `--help` lists positionals in typed order, new help text and flag order are accepted |
| BEL-32 | scree v0.7.0's Linux service unit is refused by systemd |

## Scope

Step 2 builds the remaining crates, the Nix functions, the workflows, a sample tool and the repository documents. Step 3 publishes belay, points the sample at the published revision and tags `v0.1.0`. Porting scree or cairn is out of scope.

## Decisions

Continues the phase 1 plan's table. Approving this plan answers all of them. "Departs" says what each one changes against the design or a tool.

| # | Question | Answer | Rejected option | Cost | Departs |
|---|---|---|---|---|---|
| 12 | Do servers use `run_async`? | No. As in both tools today, a server command builds its own multi-thread runtime and exits 0 on SIGINT or SIGTERM. `run_async` is for waiting commands: a single-threaded runtime. On SIGINT the process ends by that signal | One runner with a switch for the two behaviors | Every server keeps its own runtime and signal code | Design: belay-cli runs every async command. Here only waiting commands use `run_async`. A server is a `local` command: the tool builds its runtime and handles its signals |
| 13 | Who reads the shared variables (phase 1 decision 4 and "the adapter passes facts in")? | The adapter builds an `Env` value from the process and passes it in. belay crates read `<APP>_*` and the markers from that value only. `SharedArgs<T>` (the struct behind the generated `GlobalArgs`) keeps `env` on the `clap` arguments for help and validation, but reports only values typed on the command line. `Env` keeps each value as an OS string, so a database path that is not UTF-8 is used, as D-3 allows for `--db`. A path shown in a result is converted with `to_string_lossy`, so no command fails because of it | belay-core reading the process. Taking `clap`'s merged value, which loses the rule that chose a role | A test that needs `clap` and `Env` to agree must run a binary. A result shows U+FFFD for a byte that is not UTF-8, so that printed path cannot be passed back | Refines phase 1 decision 4: belay-core reads the shared variables from the `Env` value, not from the process |
| 14 | Which dependencies are added beyond the design's crate table and phase 1 decision 3? | `thiserror` in every crate with errors. `serde` and `serde_json` in belay-cli and belay-skill. `shlex` in belay-skill. `rustix-openpty` (pseudo-terminal), `rustix`, `serde_json` and `tempfile` in belay-test. For tests only: `insta` and `tempfile` in belay-skill; `tempfile` in belay-sqlite, belay-git and belay-discovery | Writing a shell tokenizer or terminal calls by hand | More crates to keep current | Crate table |
| 15 | Where is the database without `XDG_DATA_HOME` and `HOME`? | An error (`storage`, exit 8), as scree fails | cairn's relative `.local/share`, which depends on the caller's directory. scree's exit 1 for this error | A caller that relied on either old behavior changes | scree and cairn. Migration rows |
| 16 | How long does a process wait for another one's migration? | 30 seconds, then `busy`. When the database is behind, the lock also covers the tool's `setup` function (part 4) and the switch to WAL, and the migration transaction is immediate | Waiting without a limit, or only the 5 second busy timeout, which a large rebuild can exceed | A migration that runs longer than 30 seconds makes waiting calls fail `busy` | scree and cairn. Migration row |
| 17 | How do the two skill headers and `--check` results merge? | One blank line after the header, as cairn. A missing file is `Findings`. Any other read failure is `storage`. `--check` prints its result | Keeping each tool's form | Each installed skill file is stale once | scree and cairn. Migration rows |
| 18 | Is a drifted lint list caught? | Yes. `mkTool` adds a check that the tool's `clippy.toml` contains every entry of belay's list. A tool may add entries | Leave it to review, as the design does | Every tool passes `clippyToml` and must add each new belay entry when it updates belay | Design "Testing" |
| 19 | What is on the lint list? | The phase 1 list with `clap::error::Error::exit` in place of `clap::Error::exit` (clippy reports the old path as unreachable and never fires), plus `clap::Parser::try_parse_from`, `clap::Command::{get_matches, get_matches_from}`, `std::env::{args, home_dir, temp_dir}` and `dbg!` | The list as written, with one dead entry | A ported tool that calls one of the added entries changes that code | No |
| 20 | Which `ExecStart` form does the service generator write? | One escaped string, quoted as nixpkgs `escapeSystemdExecArgs` does. With scree's list form, Home Manager renders one `ExecStart=` line per word, which systemd refuses. cairn's platform assertion applies to every tool | scree's list form. For the assertion: none, as scree | The rendered unit changes for scree and for cairn: cairn's words become quoted, and `%` and `$` in `extraArgs` become literal. The assertion changes no supported setup | scree and cairn. Migration rows |
| 21 | How can the format check of a binary fail? | belay-test runs the binary with a pseudo-terminal on the stream under test, with a run without markers as the control | Pipes only, where JSON is the default and a marker check always passes | Needs a pseudo-terminal inside a Nix build, which is not verified (see "Facts") | Phase 1 plan "Streams are pipes" |
| 22 | What is in the sample? | The commands `list`, `put`, `seal`, `wait`, `serve`, `status`, `skill`, `doctor`. A conflict, a refusal, a timeout, discovery and an async command need more than one read and one write | Two commands, with several crates unused | Eight commands to maintain | Phase 1 outline |
| 23 | Does BEL-31 belong in step 2? | No. It applies decisions D-3 to D-5 on its own and must be done before the cairn port. Step 2 builds the generated skill's usage lines with positionals in typed order and does not change `--help` | Add it to the belay-cli part | `--help` and the skill can order the same positionals differently until BEL-31 is done | No |
| 24 | How is the reusable release workflow exercised? | A `publish` input. belay's `release-proof.yml` calls it with `publish: false`, which builds and packages the sample and uploads a workflow artifact, with no GitHub release | Untested until a tool port. A real release of the sample | Every push to `main` builds two release archives | No |
| 25 | What does the generated skill's command reference look like? | One layout (part 7). Global flags as a list. Then one `### <usage line>` section for each command that its record puts in the skill, with its description and one line per argument giving help, allowed values, default, whether it is required and its environment variable (scree's form). The usage line lists positionals in typed order. Then a table of exit code, name, meaning and what to do, without the retired code 6. A command group without a record gets no section | scree's layout or cairn's layout unchanged. A layout setting per tool | Both tools' installed skills change once, and prose that points at a removed heading must be edited at the port | scree and cairn. Migration row |
| 26 | Which category are socket and working-directory errors? | `storage` (8), as the design gives cairn's file and socket errors | scree's `failure` (1) | A scree caller that tests for exit 1 on these errors changes | scree. Migration rows |

### Migration rows to add to the design on approval

| Behavior that changes | Tool |
|---|---|
| Without `--db`, `<APP>_DB`, `XDG_DATA_HOME` and `HOME` the command fails with `storage` instead of using a relative directory | cairn |
| The failure to locate the database without those four moves from exit 1 to 8 | scree |
| A process that finds another one migrating waits up to 30 seconds instead of the 5 second busy timeout | scree, cairn |
| The generated skill's command reference has a new layout: exit table, usage lines, headings, argument notes, no section for a group without a record | scree, cairn |
| An installed skill file that exists and cannot be read is a `storage` error instead of stale | scree |
| `skill --check` prints its result: cairn's check is silent today, and scree's text changes | scree, cairn |
| The skill header is followed by one blank line | scree |
| The Linux service unit has one `ExecStart` line. Today's unit is refused by systemd | scree |
| The Linux service unit quotes each `ExecStart` word, and `%` and `$` in `extraArgs` are literal | cairn |
| A `CAIRN_DB` that is not UTF-8 is used instead of rejected | cairn |
| Server discovery lock, listen, query and bad reply errors move from exit 1 to 8. A second server for the same database still exits 1 | scree |
| An unreadable working directory moves from exit 1 to 8 | scree |

Also on approval: add "run `PRAGMA foreign_key_check` on both machines' databases (phase 1 decision 9)" to the work of Phase 2 in the design's Detailed Implementation Plan. That gives the run its owner: the Phase 2 plan.

## Facts checked for this plan

| Fact | Evidence |
|---|---|
| `rusqlite_migration` reads `user_version` outside its transaction, runs pending steps in one transaction with the connection's behavior, checks foreign keys after a marked step and before commit, and returns `DatabaseTooFarAhead` | 2.9.0 `src/lib.rs` (`goto`, `goto_up`), `src/fk_check.rs`, `src/errors.rs` |
| `ForeignKeyCheckError` fields are private; its `Display` names row, table and parent | 2.9.0 `src/errors.rs` |
| `rusqlite` 0.43 has `Connection::set_transaction_behavior` | `src/transaction.rs` |
| `signal_hook::low_level::emulate_default_handler(c_int)` exists with default features off | 0.4.6 `src/low_level/mod.rs`, `signal_details.rs` |
| `rustix_openpty::openpty` returns both ends of a pseudo-terminal, through `rustix` on Linux (opened without a controlling terminal) and `libc::openpty` elsewhere | 0.2.0 `src/lib.rs` |
| `clap` 4.6.10 has `Command::get_groups`, `Command::get_positionals`, `ArgGroup::get_args`, `ArgGroup::is_required_set`, `Arg::get_index` | `clap_builder` source |
| Clippy fires for every entry of the list in "belay-cli" and reports `clap::Error::exit` as unreachable | Runs on scratch crates with clippy from Rust 1.100 |
| A flake in a subdirectory of a git checkout reads `../..` when named as `./examples/sample`, and does not read it with a `path:` reference | Run with Nix 2.35.6 |
| crane builds, lints and tests a workspace in a subdirectory with path dependencies outside it, with `cargoToml`, `cargoLock` and a `postUnpack` that enters the directory | Scratch flake, `nix flake check ./examples/sample`, Linux. `cargoFmt` in that form was not run |
| The 88 tests at `15f2397`, `trybuild` included, pass in a crane `cargoNextest` check | Scratch root flake, Linux |
| In a submodule, git's git directory equals its common directory. A submodule's linked worktree has `core.worktree`. A linked worktree of a bare repository or of a separate git directory has none unless set | git 2.56.1, scratch repositories |
| A read-only open of a closed WAL database succeeds in a writable directory and creates `-wal` and `-shm` | Python `sqlite3` with SQLite 3.54.0. Not run with `rusqlite` |
| scree v0.7.0's module renders `ExecStart=<bin>`, `ExecStart=web`, ... and `systemd-analyze verify` refuses the unit | Module evaluated with Home Manager on Linux |
| The tools differ: `RestartSec` is scree only; the platform assertion is cairn only; `PATH` is set by scree only, with `:/usr/bin:/bin` on macOS and `:/run/current-system/sw/bin:/usr/local/bin:/usr/bin:/bin` on Linux; log names are `scree-web` and `cairn` | each `nix/home-module.nix` |
| Both lock files are `<db>.sock.lock`, both sockets mode 0600. Both servers exit 0 on SIGINT or SIGTERM on a multi-thread runtime | `scree/src/web/{control,mod}.rs`, `cairn/src/{control,serve}.rs` |
| scree doesn't write a blank line after the skill header, and it treats an unreadable file as stale. cairn writes one and returns an error | each `src/skill.rs` |
| `getcwd` fails in a removed directory on macOS (the `cwd` test in part 3) | **Not verified.** If the test fails on macOS, limit it to Linux and report |
| A Linux host can evaluate the `aarch64-darwin` home of the service module check, and a macOS host the Linux one | **Not verified.** Part 9's check settles it |
| Both tools ignore a bad `<APP>_FORMAT` when `--json` or `--text` is given, as `decide` does. cairn prints no warnings, so the `warning: ` form changes nothing there | `scree/src/output.rs::decide_format`, `cairn/src/output.rs::decide`; a search of `cairn/src` |
| Nix opens pseudo-terminals in a build | **Not verified.** The probe ran outside the sandbox. BEL-19's root `nix flake check` and the macOS run settle it |
| Clippy passes, with no warning, when a listed path is in a crate that the checked package does not depend on | Scratch crate with no dependencies and two `clap` paths, `cargo clippy --all-targets -- -D warnings`, exit 0, Rust 1.100.1 toolchain |
| `cargo nextest run` fails (exit 4) in a package with no tests | Same scratch crate, cargo-nextest 0.9.151 |
| Both tools name the database `<name>/<name>.db` under the data directory | `scree/src/db.rs::resolve_path`, `cairn/src/config.rs::resolve_db_path` |
| Both tools reject a bad `<APP>_FORMAT` as `usage`, exit 2 | Both pinned binaries run |
| For a group without its subcommand, scree prints help on standard error and cairn prints it inside a `usage` JSON error (pipes), both exit 2 | Both pinned binaries run |
| scree already prefixes a warning on standard error with `warning: ` | `scree/src/import.rs::warning`, `src/lib.rs` |
| Home Manager exposes a systemd unit's text only as a built file, `xdg.configFile."systemd/user/<name>.service".source` | Home Manager `modules/systemd.nix`, `buildService` |

## Step 2: build

Build the parts in the order below. A part is done when its tests and `cargo clippy --all-targets -- -D warnings` pass. Run them in `nix develop`. Each part uses only earlier parts. Every `Error` type derives `thiserror::Error`, implements `Categorize`, and does not repeat its source in its own text (`ErrorBody` appends the sources).

Root `Cargo.toml` gains each new crate under `members` and `workspace.dependencies` in the part that creates it. New shared versions: `tokio = "1"` (no features here; each crate names its own), `signal-hook = { version = "0.4", default-features = false }`, `rusqlite = { version = "0.43", features = ["bundled", "functions", "blob"] }`, `rusqlite_migration = "2.9"`, `sha2 = "0.11"`, `shlex = "2"`, `rustix = "1"`, `rustix-openpty = "0.2"`, `tempfile = "3"`, `insta = "1"`. `Cargo.lock` changes with each part.

Files changed outside the part tables:

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | As above, in parts 3 to 8 as each needs them. belay-skill's part also adds `belay-cli` to `workspace.dependencies` if it is not there |
| `crates/belay-macros/Cargo.toml`, `crates/belay-cli/examples/inventory.rs`, `scripts/check-inventory.sh` | Unchanged. None matches the private pattern of step 3 |
| `docs/designs/belay-design.md` | On approval: the Migration rows and the Phase 2 line above |
| `.gitignore` | Unchanged in step 2; the BEL-1 script changes it in step 3 |
| The sample's `Cargo.toml`, `Cargo.lock`, `flake.nix`, `flake.lock` | Created in part 10; changed in step 3, order 2 |

### 1. belay-core

```rust
// exit.rs
pub struct ExitRow { pub code: u8, pub names: &'static [&'static str],
                     pub meaning: &'static str, pub advice: &'static str }
pub const EXIT_TABLE: &[ExitRow];           // codes 0 to 8, in order

// report.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status { Done, TimedOut, Findings }
impl Status { pub fn exit(self) -> u8; }    // 0, 7, 1
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Warning(pub String);
pub trait Report { fn status(&self) -> Status; fn warnings(&self) -> &[Warning]; }

// render.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style { pub color: bool }
pub trait Render: Report {
    fn json(&self) -> serde_json::Result<String>;
    fn text(&self, style: &Style) -> String;
    fn raw(&self) -> Option<&[u8]>;         // Some: written unchanged in both formats
}

// identity.rs (adds to ToolInfo, Role, IdentityFlags)
pub const AGENT_MARKERS: [&str; 4] =
    ["CLAUDECODE", "AI_AGENT", "CLAUDE_CODE_ENTRYPOINT", "PI_CODING_AGENT"];
#[derive(Debug, Clone, Default)]
pub struct Env { pub vars: HashMap<String, OsString>,
                 pub stdin_tty: bool, pub stdout_tty: bool, pub stderr_tty: bool }
impl Env {
    pub fn get(&self, name: &str) -> Option<&str>;      // empty or not UTF-8 reads as unset
    pub fn get_os(&self, name: &str) -> Option<&OsStr>; // empty reads as unset; for paths
    pub fn marker(&self) -> Option<&'static str>;       // first set marker, list order
}
impl Role { pub fn label(self, tool: &ToolInfo) -> &'static str; } // "agent" or human_role
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RoleReason { Flag, Variable, Marker(&'static str), Terminal, Default }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Caller { pub role: Role, pub role_label: &'static str, pub role_reason: RoleReason,
                    pub author: String, pub session: Option<String>, pub session_explicit: bool }
pub fn resolve(tool: &ToolInfo, flags: &IdentityFlags, env: &Env, claude_fallback: bool)
    -> Result<Option<Caller>, ResolveError>;

// format.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Format { Json, Text }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FormatReason { Flag, Variable, Marker(&'static str), Terminal, NotTerminal }
pub fn decide(json: bool, text: bool, tool: &ToolInfo, env: &Env, is_tty: bool)
    -> Result<(Format, FormatReason), ResolveError>;
#[derive(Debug, Error)]
pub enum ResolveError {                       // all Category::Usage
    #[error("--json and --text cannot be used together")] BothFormats,
    #[error("{variable} must be {expected}, got {value:?}")]
    BadValue { variable: String, value: String, expected: String },
}

// progress.rs
pub trait Progress: Send + Sync { fn report(&self, done: u64, total: Option<u64>, message: &str); }
pub struct NoProgress;

// diagnostics.rs
#[derive(Debug, Clone, Default, Serialize)]
pub struct Diagnostics {                      // each None field is left out of the JSON
    pub role: Option<RoleReport>, pub format: Option<FormatReport>,
    pub database: Option<DatabaseReport>, pub scope: Option<ScopeReport>,
    pub server: Option<ServerReport>,         // None: the tool has no server
    #[serde(flatten)] pub tool_fields: BTreeMap<String, serde_json::Value>,
}
pub struct RoleReport { pub role: &'static str, pub reason: RoleReason }
pub struct FormatReport { pub format: Format, pub reason: FormatReason }
pub struct DatabaseReport { pub path: String, pub schema_version: Option<u32>,
                            pub supported: u32, pub problem: Option<String> }
pub struct ScopeReport { pub kind: &'static str,       // "none", "checkout", "worktree"
                         pub root: Option<String>, pub worktree: Option<String> }
pub enum ServerReport { NotRunning,
    Running { address: String, version: Option<String>, pid: Option<u32> },
    Unreachable { problem: String } }         // serialized with a "state" tag
impl Report for Diagnostics;  impl Render for Diagnostics;
```

`ToolInfo` is unchanged. `Role` gains `Serialize`. All report structs and enums derive `Debug, Clone, Serialize`. Enum values serialize in snake case. `Marker(name)` serializes as `{"marker":"<name>"}`.

Every path in a result, here and in later parts, is a `String` made with `to_string_lossy`. `serde` refuses to serialize a path that is not UTF-8, so no result type holds a `PathBuf`.

Rules:

* `resolve` returns `Ok(None)` when `human_role` is `None`. Role: `flags.role` (`Flag`), else `<APP>_ROLE` (`Variable`; a value other than `agent` or the human name is `BadValue` with `expected` = `agent or <human name>`), else a set marker gives agent (`Marker(name)`), else human when `stdin_tty && stdout_tty` (`Terminal`), else agent (`Default`). `Role::label` returns `human` for `Human` when `human_role` is `None`.
* Author: `flags.author` if not empty, else `<APP>_AUTHOR`, else the role label. Session: `flags.session` if not empty, else `<APP>_SESSION`, else, with `claude_fallback`, `CLAUDE_CODE_SESSION_ID`. `session_explicit` is true for the first two.
* `decide`: both flags, else the flag, else `<APP>_FORMAT` (`json` or `text`, case-sensitive; another value is `BadValue` with `expected` = `json or text`), else a marker means JSON, else text on a terminal, JSON otherwise. An `<APP>_FORMAT` that is not UTF-8 is also `BadValue`, with the value converted lossily. The role is not an input.
* `Diagnostics` is a result with status `Done` and no warnings. `json()` is the compact serialization, `raw()` is `None`. `text()` ignores the style and writes these lines for the present parts, in this order, then one `<key>: <compact JSON>` line per tool field in key order. `<reason>` is the snake case name, or `marker <NAME>`:

  ```text
  role: <role> (<reason>)
  format: <json|text> (<reason>)
  database: <path> (schema <version|unknown> of <supported>[, <problem>])
  scope: none | checkout <root> | worktree <worktree> of <root>
  server: not running | running at <address>, version <v|unknown>, pid <p|unknown> | unreachable: <problem>
  ```

Exit table (`meaning` and `advice` are the exact strings; `none` under Names means `names: &[]`):

| Code | Names | Meaning | Advice |
|---|---|---|---|
| 0 | none | `Success` | `Read the result on standard output.` |
| 1 | `failure` | `Unexpected error, or a check that found problems` | `With an error, report it. With a result and no error, read the findings.` |
| 2 | `usage` | `Malformed command line or request` | `Fix the command. Run it with --help.` |
| 3 | `not_found` | `Missing target or no running server` | `Check the id, or start the server.` |
| 4 | `invalid`, `refused` | `Content rejected, or a rule forbids the action` | `Read the message. Do not retry unchanged.` |
| 5 | `conflict` | `Another writer got there first` | `Read the current state, merge, then retry. Do not drop the check that failed.` |
| 6 | none | `Retired, never assigned` | `` |
| 7 | none | `Timed out, and a result is printed` | `Run the command again to keep waiting.` |
| 8 | `storage`, `busy` | `Database, schema or file system error` | `Retry once if the code is busy. Otherwise report it.` |

| File | Change |
|---|---|
| `crates/belay-core/src/{exit,report,render,format,progress,diagnostics}.rs` | Create |
| `crates/belay-core/src/identity.rs` | Add the items above |
| `crates/belay-core/src/lib.rs` | Export them |
| `crates/belay-core/tests/contract.rs` | Create |
| `crates/belay-core/src/error.rs`, `Cargo.toml` | Unchanged. `error.rs` already holds `Category`, `Categorize` and `ErrorBody` |

`tests/contract.rs` cases and results:

* Every code 0 to 8 appears once, in order. Each `Category` has a row for `exit()` that lists `code()`. `Status` exits are 0, 7, 1.
* Role: each step of the rule wins over all later ones; each of the four markers. An empty marker, role, author and session count as unset. Also a terminal on only one of stdin and stdout gives agent (`Default`); bad `<APP>_ROLE` is `BadValue`; no human role gives `None`; session fallback on and off.
* Format, the design's cases with prefix `T` and human role `human`: (`--json`, terminal) JSON/`Flag`; (`T_FORMAT=text`, marker, terminal) text/`Variable`; (marker, terminal) JSON/`Marker`; (`T_ROLE=human`, marker, terminal) JSON/`Marker`; (`T_ROLE=agent`, no marker, terminal) text/`Terminal`; (no marker, piped input, terminal output) text/`Terminal`. `decide` takes no role argument; the design's `--role` rows are proven against binaries in `parse.rs` (part 3) and `role-format` (part 8). Also both flags `BothFormats`, bad `T_FORMAT` and a `T_FORMAT` that is not UTF-8 `BadValue`, no terminal JSON/`NotTerminal`.
* Diagnostics: JSON of an empty value is `{}`. A tool field appears at the top level. A server without a version renders `unknown`.

### 2. belay-macros

`#[derive(belay_core::Report)]` with `#[report(done)]` implements `::belay_core::Report`: status `Done`, warnings `&[]`. It accepts structs and enums, generics included. No attribute, another key, or a second attribute is a build error with the message `#[derive(Report)] accepts exactly one #[report(done)]; implement belay_core::Report by hand`.

| File | Change |
|---|---|
| `crates/belay-macros/src/report.rs` | Create |
| `crates/belay-macros/src/lib.rs` | Add `#[proc_macro_derive(Report, attributes(report))]` |
| `crates/belay-core/src/lib.rs` | `pub use belay_macros::Report;` beside the trait |
| `crates/belay-macros/tests/report.rs` | Create: a struct, a generic struct and an enum report `Done` and no warnings |
| `crates/belay-macros/tests/ui/report_missing.rs`, `report_other_key.rs`, `report_twice.rs` and their `.stderr` | Create. `tests/ui.rs` already globs the folder |

### 3. belay-cli

```rust
// parse.rs
pub trait Parsed: clap::Parser { fn globals(&self) -> Globals; }
pub struct Cli { /* tool, env, globals, format, reason, caller,
                     out: RefCell<Box<dyn Write>>, err: RefCell<Box<dyn Write>> */ }
impl Cli {
    pub fn parse<A: Parsed>(tool: &'static ToolInfo, args: Vec<OsString>, env: Env)
        -> Result<(Cli, A), ExitCode>;
    pub fn tool(&self) -> &'static ToolInfo;
    pub fn env(&self) -> &Env;
    pub fn globals(&self) -> &Globals;
    pub fn format(&self) -> (Format, FormatReason);     // for results
    pub fn style(&self) -> Style;                       // color: stdout terminal, NO_COLOR unset
    pub fn caller(&self) -> Option<&Caller>;
    pub fn cwd(&self) -> Result<PathBuf, CliError>;
    // output.rs
    pub fn emit<T: Render>(&self, value: &T) -> Result<(), CliError>; // print now, then flush
    pub fn warn(&self, warning: &Warning);              // `warning: <message>` on stderr now; for a call about to fail
    pub fn finish<T: Render, E: Categorize>(self, r: Result<T, E>) -> ExitCode;
    pub fn help_as_usage(self, cmd: clap::Command) -> ExitCode;       // help on stdout, exit 2
}
pub fn args_from_process() -> Vec<OsString>;
pub fn env_from_process() -> Env;                       // keeps every value; skips a name that is not UTF-8
pub unsafe fn clear_empty_vars(prefix: &str);           // removes empty `<prefix>_*`
// run_async.rs
pub fn run_async<F: Future>(f: F) -> Result<F::Output, CliError>;
#[derive(Debug, Error)]
pub enum CliError {
    #[error("cannot read the current directory")] Cwd(#[source] io::Error),          // Storage
    #[error("cannot start the async runtime")] Runtime(#[source] io::Error),         // Storage
    #[error("cannot write the output")] Output(#[source] io::Error),                 // Storage
    #[error("cannot serialize the result")] Serialize(#[source] serde_json::Error),  // Failure
}
```

`Cli::parse` and the argument sources:

* A tool's `main` calls, in this order, `unsafe { clear_empty_vars(TOOL.env_prefix) }` as its first statement, then `Cli::parse(&TOOL, args_from_process(), env_from_process())`.
* `clap` reads the process environment itself. The passed `Env` supplies identity and format facts. Tests that need both to agree run a binary.
* Help and version print to standard output and return exit 0.
* The `clap` kind `DisplayHelpOnMissingArgumentOrSubcommand` (a command group without its subcommand) returns 2 and prints to standard error: in text format the help as `clap` renders it, with no `error: ` prefix; in JSON format a `usage` `ErrorBody` whose `message` is that help. Its format is chosen as for any other parse error.
* A tool's root command has an optional subcommand and does not set `arg_required_else_help`. For a bare call the tool calls `help_as_usage`, which prints help on standard output and returns 2. A tool that makes the root subcommand required gets the previous rule instead.
* Any other `clap` error is `usage`. Its format comes from `decide` with `--json` and `--text` read from the raw arguments before `--`, and the standard error terminal. If `decide` fails, use JSON. JSON: `ErrorBody { code: "usage", message }`, where `message` is the rendered `clap` error without the leading `error: ` and trailing newline. Text: `error: <message>`.
* Then `decide` for results, and `resolve` with `claude_fallback` true. A `ResolveError` is printed the same way as a parse error.
* `clap` validates `<APP>_ROLE` through the argument's `env` setting, so a binary reports a bad value as a `clap` `usage` error. `ResolveError::BadValue` for the role is reachable only by calling `resolve` directly.

`global.rs`: the private `read` function behind `SharedArgs<T>` takes `db`, `role`, `author` and `session` only when `ArgMatches::value_source` is `CommandLine` (decision 13). The `env` settings stay.

Output:

* `finish` writes the result to standard output, then one `warning: <message>` line per warning to standard error, in both formats, and returns the status's exit code. JSON is `json()` plus a newline. Text is `text()`, with a newline added if it is not empty and has none. `raw()` bytes are written unchanged.
* On `Err`, the error goes to standard error as `ErrorBody` JSON or `error: <message>`, in the format `decide` gives for the standard error terminal. The exit code is the category's.
* A broken pipe stops writing and keeps the exit code. Another write error becomes `CliError::Output` on standard error, exit 8. A failed `json()` is `CliError::Serialize`.
* `emit` writes the value and then its warnings, as `finish` does, and flushes.
* `Cli` writes through the two writers in its fields. `parse` sets them to the process streams. A `#[cfg(test)] fn with_writers(self, out, err) -> Cli` replaces them, so unit tests in `output.rs` can pass buffers and a writer that fails.
* `env_from_process` fills the three `*_tty` fields with `std::io::IsTerminal`.

`run_async` builds a current-thread runtime (`enable_all`), registers a `tokio` SIGINT stream before it first polls `f`, and selects between them. On SIGINT it drops `f`, drops the runtime (which waits for blocking threads), then calls `signal_hook::low_level::emulate_default_handler(SIGINT)`, so the process ends by the signal. SIGTERM keeps its default action. A runtime or signal setup failure is `CliError::Runtime`. It must not be called inside a runtime.

`lints/clippy.toml`:

* `disallowed-methods`: `std::process::exit`, `clap::Parser::{parse, try_parse, parse_from, try_parse_from}`, `clap::Command::{get_matches, get_matches_from}`, `clap::error::Error::exit`, `std::env::{args, args_os, var, var_os, vars, vars_os, current_dir, home_dir, temp_dir}`, `std::io::{stdin, stdout, stderr}`, one `{ path = "..." }` entry each.
* `disallowed-macros`: `std::print`, `std::println`, `std::eprint`, `std::eprintln`, `std::dbg`.

| File | Change |
|---|---|
| `crates/belay-cli/src/{parse,output,run_async}.rs` | Create |
| `crates/belay-cli/src/lib.rs`, `global.rs` | Export; decision 13 |
| `crates/belay-cli/Cargo.toml` | Add `serde`, `serde_json`, `tokio` (features `rt`, `signal`, `macros`), `signal-hook`; `serde` and `serde_json` leave the dev-dependencies |
| `crates/belay-cli/lints/clippy.toml` | Create |
| `crates/belay-cli/src/bin/belay-testtool.rs`, `belay-testtool-plain.rs`, `src/bin/shared/mod.rs` | Create. A test tool with identity (name `belaytt`, prefix `BELAYTT`, `human_role: Some("human")`) and one without (name `belaytp`, prefix `BELAYTP`), both with version `env!("CARGO_PKG_VERSION")`. `big` is `{"text":"..."}` in JSON; the text form of `caller` and `cwd` is their JSON. Commands: `ok [--outcome done\|timed-out\|findings] [--warn <TEXT>]...` (JSON `{"outcome":"<value>"}`, text `outcome: <value>`), `raw` (the bytes `raw\x00\xff`), `big` (1 MiB of `x` as text), `fail <CATEGORY>` (a `Category::code()` value; message `failed`), `caller` (JSON of `Option<Caller>`, `null` without one), `cwd` (JSON `{"cwd":"..."}`), `env-db` (the bytes of `env().get_os("BELAYTT_DB")` as a raw result), `global-db` (JSON `{"db":<Globals.db, lossy, or null>}`), `group item` (a group whose subcommand is required; `item` prints as `ok`), `hang` (inside `run_async`: `emit` `ready` on stdout, hold a guard that prints `dropped` to stderr, wait forever). No subcommand calls `help_as_usage` |
| `crates/belay-cli/tests/{parse,output,no_identity,interrupt}.rs` | Create. They run the two binaries with a cleared environment |
| `crates/belay-cli/tests/global.rs` | Add the value source cases |

Test cases:

* `parse.rs`: bad flag gives exit 2 with JSON on a pipe; `--text` gives `error: `; `--json --text` gives exit 2 JSON; in `-- --text` the flag after `--` does not set the error format (stderr is JSON); `--help` and `--version` exit 0 on stdout; no arguments gives help on stdout, empty stderr, exit 2; `group` gives exit 2, empty stdout and a `usage` JSON error on stderr, and `--text group` gives help on stderr that does not start with `error: `; bad `BELAYTT_FORMAT` is `usage` JSON; empty `BELAYTT_ROLE` is ignored; `BELAYTT_ROLE=bogus caller` gives exit 2 and a `usage` JSON error; `env-db` with a `BELAYTT_DB` that is not UTF-8 writes the same bytes; `global-db` prints `null` with only `BELAYTT_DB=a.db` set, and `b.db` when `--db b.db` is also given; `caller` reports `Variable` for `BELAYTT_ROLE=agent` and `Flag` when `--role human` follows the subcommand with that variable set.
* `output.rs`: each outcome gives exit 0, 7, 1 with a result; each category gives its exit and code; warnings go to stderr in order and stdout stays parseable; `raw` bytes are identical with `--json` and `--text`; `big | closed pipe` exits 0 with empty stderr; `help_as_usage` exit 2; `cwd` started by `sh -c 'cd "$1" && rmdir "$1" && exec "$2" cwd'` gives exit 8, code `storage`.
* Unit tests in `output.rs`: newline rules, empty text, a writer that fails with another error gives exit 8.
* `no_identity.rs`: `--role` is a `clap` error; `caller` prints JSON `null`; format and parse error rules hold.
* `interrupt.rs`: start `hang`, read `ready`, run `sh -c "kill -INT <pid>"`; within 5 seconds the process ends with signal 2 and stderr holds `dropped`.
* `global.rs`: command line beats variable at any level. The variable cases run in `parse.rs` through `global-db`, so no test sets a variable in its own process.

### 4. belay-sqlite

```rust
pub use rusqlite;                       // features from the workspace entry
pub struct Database { pub migrations: &'static [&'static str],
                      pub setup: fn(&Connection) -> rusqlite::Result<()> }
pub fn resolve_path(tool: &ToolInfo, flag: Option<&Path>, env: &Env) -> Result<PathBuf, Error>;
impl Database {
    pub fn open(&self, path: &Path) -> Result<Connection, Error>;
    pub fn open_read_only(&self, path: &Path) -> Result<Connection, Error>;
    pub fn schema_version(conn: &Connection) -> Result<u32, Error>;
    pub fn report(&self, path: &Path) -> DatabaseReport;
}
pub fn write<T, E: From<Error>>(conn: &mut Connection,
    f: impl FnOnce(&Transaction) -> Result<T, E>) -> Result<T, E>;
pub enum Error {
    Location { variable: String },      // "cannot locate the database: set --db, {variable}, XDG_DATA_HOME or HOME"
    Directory { path: PathBuf, source: io::Error },       // "cannot create {path}"
    Lock { path: PathBuf, source: io::Error },            // "cannot lock {path}"
    LockTimeout { path: PathBuf },      // Busy. "another process is still migrating; {path} stayed locked"
    SchemaTooNew { found: u32, supported: u32 },
        // "database schema version {found} is newer than this binary supports ({supported}); upgrade the program"
    ForeignKeys { path: PathBuf, total: usize, rows: String },
    Busy(rusqlite::Error),              // Busy. "database busy"
    Sqlite(rusqlite::Error),            // "database error"
    Migration(String),                  // "migration failed: {0}", any other rusqlite_migration error
}
impl From<rusqlite::Error> for Error;   // locked or busy: Busy, else Sqlite
```

All categories except `Busy` and `LockTimeout` are `Storage`.

* `resolve_path`: `flag`, else `<APP>_DB`, else `$XDG_DATA_HOME/<name>/<name>.db` (all three variables read with `Env::get_os`), else `$HOME/.local/share/<name>/<name>.db`, else `Location`. `<name>` is `tool.name`. A relative `XDG_DATA_HOME` is used as given, as both tools do. Empty values are unset (from the command line an empty `--db` never arrives: `clap` rejects it, phase 1 decision 11).
* `open`:
  1. Create the parent directory.
  2. Open, set a 5 second busy timeout.
  3. Read `user_version`. Newer than `migrations.len()`: `SchemaTooNew`, with nothing written.
  4. If behind, lock `<db>.migrate.lock` (`File::try_lock` every 25 ms, 30 seconds, then `LockTimeout`) and read the version again, with the same refusal.
  5. Run `setup`, then set `journal_mode=WAL`.
  6. If behind, set `foreign_keys` off and the transaction behavior to immediate, run `to_latest` with `foreign_key_check()` on the last step, restore deferred, release the lock.
  7. Set `foreign_keys` on.
* `rusqlite_migration` errors map: its `RusqliteError` to `Busy` or `Sqlite` with the inner error; `ForeignKeyCheck` to `ForeignKeys`; `DatabaseTooFarAhead` to `SchemaTooNew`, with `found` read again from `user_version`; the rest to `Migration`. A violation in a `WITHOUT ROWID` table reaches belay as `Sqlite`, not `ForeignKeys`, because the library reads a numeric row id. No current schema has such a table.
* Decision 9: the upgrade rolls back and the schema and rows are unchanged. `ForeignKeys` reads: `{total} rows in {path} break a foreign key, so it was not upgraded. List them with: sqlite3 {path} 'PRAGMA foreign_key_check'. Back the file up, delete or correct those rows, and run the command again.` followed by up to 10 lines of the library's row text (`rows`).
* An empty `migrations` list skips steps 4 and 6.
* `<db>.migrate.lock` is never removed.
* The lock is the internal function `fn lock_migration(path: &Path, timeout: Duration) -> Result<File, Error>`; `open` passes 30 seconds.
* `open_read_only` opens with the read-only flag, sets the busy timeout and refuses a newer version. It runs no `setup`, creates no database and does not migrate. SQLite may create `-wal` and `-shm` files. A missing file is the `Sqlite` error (cannot open).
* `report` never fails: it fills `path`, `supported`, the version if readable without the newer check, and `problem` (`missing`, `newer than supported`, `behind`, or the error text). It creates no database.
* `write` runs `f` in an immediate transaction and commits on `Ok`.

| File | Change |
|---|---|
| `crates/belay-sqlite/Cargo.toml` | Create. `belay-core`, `rusqlite`, `rusqlite_migration`, `thiserror`; dev `tempfile` |
| `crates/belay-sqlite/src/lib.rs`, `src/migrate.rs` | Create |
| `crates/belay-sqlite/tests/migrate.rs` | Create |
| `crates/belay-sqlite/tests/fixtures/cairn_v1.sql` to `cairn_v4.sql` | Create from `SCHEMA_V1` to `SCHEMA_V4` in `cairn/src/db.rs`. File N is the one step from version N-1 to N, used in order in `migrations` |

Test cases:

* Path precedence for all five outcomes, empty values included. An `<APP>_DB` that is not UTF-8 is returned unchanged.
* Fresh database: version 4, `journal_mode` WAL, `foreign_keys` 1, busy timeout 5000. `setup` that sets `auto_vacuum=FULL` leaves `auto_vacuum` 1.
* From each version 0 to 3: ends at 4.
* cairn 3 to 4 with one row each in `artifacts`, `revisions`, `blobs`, `revision_files`, `comments`, `embeds`: every count stays 1.
* A step that calls a function registered by `setup` migrates.
* Version 9: `SchemaTooNew`, the database file's bytes unchanged.
* A violation already present, and one made by a step: `ForeignKeys` with the repair text, version and rows unchanged.
* Two processes (the test runs its own binary twice with an ignored helper test) upgrade the step `CREATE TABLE once(x); INSERT INTO once VALUES (sleep_ms(500))`, where the helper's `setup` registers `sleep_ms` (sleeps, returns its argument). Each helper opens only after a barrier file appears, which the test creates when both are running, so the upgrades overlap: both succeed, one row. Once while writing the test, remove the lock call, see the test fail, and restore it.
* A held lock with a short timeout (a unit test of `lock_migration`): `LockTimeout`, category `Busy`. A held write lock in `write`: category `Busy`.
* If the foreign key cases cannot pass with the library, stop and report. The design's fallback is belay's own migration code, which needs a plan change.
* `open_read_only`: missing file errors and creates nothing; newer refused; old version opens. `report` for missing, current, behind and newer. `report` for a missing database whose name is not UTF-8 serializes, with U+FFFD in `path` (the file is not created, because macOS refuses such a name).

### 5. belay-git

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope { None, Checkout { root: PathBuf }, Worktree { root: PathBuf, worktree: PathBuf } }
pub fn detect(dir: &Path) -> Result<Scope, Error>;
impl Scope { pub fn report(&self) -> ScopeReport; }
pub enum Error { Run { dir: PathBuf, source: io::Error },      // "cannot run git in {dir}"
                 Path { path: PathBuf, source: io::Error } }   // "cannot resolve {path}"
```

Both are `Storage`. `Ok(Scope::None)` covers a non-zero git exit and a bare repository. `Err` means git could not start (git missing, `dir` missing) or a reported path cannot be made canonical. A tool that treats these as no scope today writes `unwrap_or(Scope::None)` when ported.

The code starts from `scree/src/scope.rs::detect` without the `--show-superproject-working-tree` check, so a submodule is its own project. Git runs with `dir` as its current directory:

1. `git rev-parse --is-bare-repository`. A failure, or any output but `false`, is `None`.
2. `git rev-parse --path-format=absolute --show-toplevel --git-dir --git-common-dir`. A failure is `None`. Make the three paths canonical.
3. Git directory equal to the common directory: `Checkout` with the top level as `root`.
4. Otherwise the main root is `git config --get core.worktree`, run in the common directory and joined to it; if that is unset, the parent of a common directory named `.git`; otherwise the result is `None`. A main root equal to the top level is `Checkout`, any other is `Worktree`.

Output is read as bytes, not through `from_utf8_lossy` as scree does, with the final newline removed. `Scope` paths are canonical and may be any bytes. `head` and `resolve_commit` stay in scree. As in scree, `detect` does not clear `GIT_DIR` or `GIT_WORK_TREE`.

| File | Change |
|---|---|
| `crates/belay-git/Cargo.toml` (`belay-core`, `thiserror`; dev `tempfile`), `src/lib.rs`, `tests/scope.rs` | Create |
| `flake.nix` | Add `git` to the dev shell |

Test cases (real repositories, `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_DIR` and `GIT_WORK_TREE` removed; `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME` and `GIT_COMMITTER_EMAIL` set to test values; every `git init` passes `-c init.defaultBranch=main`; adding a submodule passes `-c protocol.file.allow=always`; expected paths are made canonical):

| Directory | Result |
|---|---|
| Outside a repository; inside `.git` | `None` |
| Main checkout, and a subdirectory of it | `Checkout` |
| Linked worktree | `Worktree` with the main root |
| Submodule | `Checkout` of the submodule |
| Linked worktree of a submodule | `Worktree` with the submodule root |
| Bare repository; linked worktree of it | `None` |
| Separate git directory, main checkout | `Checkout` |
| Its linked worktree, without `core.worktree` | `None` |
| Its linked worktree, with `core.worktree` | `Worktree` |
| Through a symlink | Canonical paths |
| A missing directory | `Err(Run)` |

### 6. belay-discovery

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerStatus<T> {
    pub version: Option<String>, pub pid: Option<u32>,   // left out when None
    #[serde(flatten)] pub app: T,                        // T has no `version` or `pid` field
}
impl<T> ServerStatus<T> { pub fn current(version: &str, app: T) -> ServerStatus<T>; }  // this process id
// Claim, Bound, Answerer and Error derive Debug
pub struct Claim;                                        // holds the lock
impl Claim {
    pub fn acquire(db: &Path) -> Result<Claim, Error>;
    pub fn bind(self) -> Result<Bound, Error>;
}
pub struct Bound;                                        // drop removes the socket, then unlocks
impl Bound { pub fn answerer<T: Serialize>(&self, status: &ServerStatus<T>) -> Result<Answerer, Error>; }
pub struct Answerer;
impl Answerer { pub async fn run(self) -> Result<Infallible, Error>; }   // Send; runs until dropped
pub fn query<T: DeserializeOwned>(db: &Path) -> Result<Option<ServerStatus<T>>, Error>;  // blocking
pub fn report<T: DeserializeOwned>(db: &Path, address: impl Fn(&T) -> String) -> ServerReport;
pub enum Error {
    Lock { path: PathBuf, source: io::Error },           // "cannot lock {path}"                  Storage
    AlreadyServing { db: PathBuf, holder: Option<Box<ServerStatus<serde_json::Map<String, Value>>>> },
                                                         // "a server is already serving {db}"    Failure
    Listen { path: PathBuf, source: io::Error },         // "cannot listen on {path}"             Storage
    Query { path: PathBuf, source: io::Error },          // "cannot ask the server at {path}"     Storage
    Reply { path: PathBuf, reason: String },             // "bad reply from {path}: {reason}"     Storage
}
```

* Start from `cairn/src/control.rs`. The lock file `<db>.sock.lock` is created with default permissions and never removed. The socket `<db>.sock` is set to 0600 and removed when `Bound` drops. The database's directory must exist.
* `acquire` takes the lock without waiting. If it is held, it queries the holder and returns `AlreadyServing`, with `holder` `None` when the query fails. A tool builds its own message from `holder` (for example the URL in `app`).
* `bind` replaces a stale socket, leaves any other file alone (binding then fails), and sets the listener non-blocking. Clients that connect before `run` wait in the backlog.
* `answerer` serializes the status once (a reply over 4096 bytes is `Reply`) and clones the listener. `run` must be inside a `tokio` runtime: it converts the listener with `tokio::net::UnixListener::from_std` there, and returns `Listen` if that fails. As in cairn, a failed `accept` waits 100 ms and tries again, so `run` returns no other error. The tool spawns it and keeps `Bound` until its listeners have stopped.
* Protocol as today: one request line (`status`), one reply line; another request gets `{"error":"unknown request"}`. Limits: request 64 bytes, reply 4096, 2 seconds on each side.
* `query` returns `None` for the error kinds `NotFound`, `NotADirectory`, `ConnectionRefused`, `InvalidInput`.
* `report` maps `Ok(None)` to `NotRunning`, a status to `Running`, an error to `Unreachable`.

| File | Change |
|---|---|
| `crates/belay-discovery/Cargo.toml` (`belay-core`, `serde`, `serde_json`, `thiserror`, `tokio` `net`, `io-util`, `time`, `rt`; dev `tempfile`, `tokio` `macros`, `rt-multi-thread`), `src/lib.rs`, `tests/discovery.rs` | Create |

Test cases: round trip with version and process id; a second claim while the first server runs gives `AlreadyServing` with `holder` set; a second claim after `bind` and before `run` gives it with `holder` `None`, after the 2 second query limit; the claim succeeds after drop; drop removes the socket; stale socket replaced and `query` on it gives `None`; a regular file at the socket path is left unchanged and `bind` fails; socket mode 0600; unknown request reply; a stalled client does not block the next query; a peer that never replies fails within 3 seconds; an oversized reply is `Reply`; a reply without `version` and `pid` reads as `None`; a struct with only the tool fields reads a new reply; `report` for the three states.

### 7. belay-skill

```rust
pub struct Skill<'a> {
    pub tool: &'a ToolInfo, pub description: &'a str,    // one line
    pub template: &'a str, pub slots: &'a [(&'a str, &'a str)],
    pub command: clap::Command, pub specs: Vec<CommandSpec>,
    pub advice: &'a [(u8, &'a str)],                     // replaces a row's default advice
}
impl Skill<'_> {
    pub fn generate(&self) -> Result<Generated, Error>;
    pub fn check(&self, path: &Path) -> Result<SkillCheck, Error>;
}
pub struct Generated(pub String);                        // Report Done; raw() is the file
pub enum SkillState { Current, Different, Missing }
pub struct SkillCheck { pub path: String, pub state: SkillState }
    // Report: Done if Current, else Findings. JSON {"path","state"}. Text "<state>: <path>",
    // <state> as in JSON: current, different or missing
pub enum Error {
    UnknownSlot(String),            // "the skill template names an unknown slot {0}"
    UnusedSlot(String),             // "the skill template does not use the slot {0}"
    UnterminatedSlot,               // "the skill template has an unterminated slot"
    ReservedSlot(String),           // "the slot name {0} is built in"
    Description,                    // "the skill description must be one line"
    UnknownExit(u8),                // "advice names exit code {0}, which has no row"
    MissingRecord(String),          // "the command {0} has no record"
    Read { path: PathBuf, source: io::Error },           // Storage. "cannot read {path}"
}                                                        // the rest are Failure
pub mod testing { pub fn assert_prose_parses(skill: &Skill<'_>); }
```

`generate` returns an error where the phase 1 outline returned a `String`. `Generated::json()` is the file as one JSON string. A `None` `version` or `pid` in `ServerReport::Running` is left out of its JSON.

File layout, ending in exactly one newline. `hash` is the SHA-256 of the body in lower-case hex. The blank line is not part of the body. The hash covers `{body}` including its final newline. The body has all its trailing newlines removed and one added.

```text
---
name: {tool.name}
description: {description}
{tool.name}_version: {tool.version}
hash: {hash}
---

{body}
```

* The body is the template with one pass of `{{name}}`. `{{` starts a slot and the next `}}` ends it; the name is the text between, not trimmed, so `{{ x }}` is `UnknownSlot`. No closing `}}` is `UnterminatedSlot`. Advice for code 6 is `UnknownExit`. Slot values lose trailing white space and are not rescanned (cairn trims both ends; decision 25 covers the change). `reference` and `input` are built in; the template must use both, and a tool slot of that name is `ReservedSlot`. A template without `reference` or `input` is `UnusedSlot` with that name.
* `input` (with the tool name filled in):

  ```text
  Pass long or Markdown text through standard input with a quoted heredoc, so the shell changes nothing:

      {name} <command> --<field>-file - <<'EOF'
      Text with `backticks`, $(parentheses) and "quotes" arrives as written.
      EOF

  Only one argument per call can read standard input. For several long fields, write each to a file and pass its `--<field>-file` flag.
  ```

* `reference`. `generate` clones `command` and calls `build()` on the clone, so positional indexes are set. It then skips the generated `help` subcommand, the `help` and `version` arguments, and every command or argument that `clap` marks hidden (`hide`). A command whose record has `in_skill` false is also skipped. The text is:

  ```text
  Global flags, accepted by every command:

  - <argument bullet>

  ### `<usage line>`

  <about>

  - <argument bullet>

  Exit codes:

  | Code | Name | Meaning | What to do |
  | --- | --- | --- | --- |
  | 0 |  | Success | Read the result on standard output. |
  ```

  One section per command that has a record with `in_skill`, in `clap` order, depth first, separated by one blank line. A section without `about` or without non-global arguments leaves that block and its blank line out. A command without subcommands and without a record is `MissingRecord`. A group without a record gets no section; its children do. The `Name` cell holds the row's names, each in backticks, joined by `, `, and is empty for none. The table has every row of `EXIT_TABLE` except 6, with the tool's advice where given.
* Usage line: starts with the tool name and the command path, then positionals by index, then `[OPTIONS]` if there are other non-global flags, then `<COMMAND>` or `[COMMAND]`. A required positional is `<NAME>`, an optional one `[NAME]`, with `...` when it repeats. A positional that shares an argument group with flags is written with them in its own position, such as `<ID> <BODY|--body-file <PATH>>`; angle brackets if the argument or the group is required, square otherwise. This does not use `clap`'s usage line, which lists such groups first.
* Argument bullet: `` `--flag <VALUE>`: help (values: a, b; default x; required; env X) ``, parts omitted when empty (the form in `scree/src/skill.rs::describe`).
* `check` compares bytes. `NotFound` is `Missing`; another read error is `Read`.
* `assert_prose_parses` reads the template and tool slots (not the built-ins). It joins lines ending in `\`, takes every line, in a fenced block or indented four spaces, whose first word is the tool name, splits them with `shlex`, cuts at the first word that starts with `<<` or equals `|`, `>`, `>>`, `&&` or `;`, and parses the words with the command. Heredoc content lines are skipped up to the delimiter. Help and version count as parsed. An unbalanced quote, a parse error or no command found panics with the line.

| File | Change |
|---|---|
| `crates/belay-skill/Cargo.toml` (`belay-core`, `clap`, `sha2`, `shlex`, `serde`, `serde_json`, `thiserror`; dev `clap` `derive`, `env`, `belay-cli`, `insta`, `tempfile`) | Create |
| `crates/belay-skill/src/{lib,reference,template,testing}.rs`, `tests/skill.rs`, `tests/snapshots/skill__reference.snap` | Create |

Test cases: one snapshot, named `reference`, of a test tool with a group, a hidden command, a hidden group, a `web`-style command with a child, a text positional after an `ID`, a required group of flags; header fields and hash over the body; each `Error` variant; values containing `{{x}}` kept; advice replaced; usage line `<ID> <BODY|--body-file <PATH>>`; check `Current`, `Different` (one added byte), `Missing`, and a directory as `Read`; prose cases for fence, indented block, heredoc opener, continuation, pipe, a bad line (panics) and no line (panics).

### 8. belay-test

```rust
pub struct Binary<'a> { pub path: &'a Path, pub tool: &'a ToolInfo,
                        pub ok: &'a [&'a str],      // succeeds on an empty database, e.g. ["list"]
                        pub bad: &'a [&'a str] }    // a parse error
pub fn check_binary(b: Binary<'_>);                 // panics with the check's name
pub fn assert_error(out: &std::process::Output, category: Category);
pub fn assert_status(out: &std::process::Output, status: Status);
```

The `Run` column below names every stream that is a terminal. All other streams are pipes.

Every run removes inherited `<APP>_*` variables, the four markers, `CLAUDE_CODE_SESSION_ID` and `NO_COLOR`, sets `HOME`, `XDG_DATA_HOME` and `<APP>_DB` inside a temporary directory, runs there, closes standard input and fails after 10 seconds. "Terminal" means that stream alone is a pseudo-terminal from `rustix_openpty::openpty`. The parent keeps the child side open, reads without blocking until the child has exited and the buffer is empty, and drops `\r`. It drains every stream while it polls the child, so it does not use `wait-timeout`, which waits without reading and lets a full buffer block the child.

| Check name | Run | Expected |
|---|---|---|
| `parse-error` | `bad`, pipes | Exit 2, empty stdout, stderr JSON with code `usage` |
| `error-text-control` | `bad`, stderr terminal, no marker | stderr starts `error: ` |
| `error-marker` | `bad`, stderr terminal, `CLAUDECODE=1` | stderr JSON, code `usage` |
| `text-control` | `ok`, stdout terminal, no marker | Exit 0, stdout is not a JSON value |
| `marker` | `ok`, stdout terminal, each marker in turn | stdout is JSON |
| `format-flags` | stdout terminal: `ok --text` with `CLAUDECODE=1`; `ok --json` without a marker | Not JSON; JSON |
| `format-variable` | stdout terminal: `ok` with `CLAUDECODE=1` and `<APP>_FORMAT=text`; `ok` without a marker and `<APP>_FORMAT=json` | Not JSON; JSON |
| `role-format` | With a human role, stdout terminal: `--role <human> ok` with `CLAUDECODE=1`; `--role agent ok` without a marker | JSON; not JSON |
| `skill-stale` | pipes: `skill --check <file holding "stale">` | Exit 1, a result on stdout |
| `skill-current` | pipes: `skill` written to a file, then `skill --check` it | Exit 0 and 0 |

Without a human role, `role-format` is skipped. Every checked tool has `skill [--check <PATH>]`; a tool without it fails the skill checks.

`assert_error`: exit equals `category.exit()`, stdout empty, the last stderr line is JSON with `category.code()`. `assert_status`: exit equals `status.exit()` and stdout is not empty.

| File | Change |
|---|---|
| `crates/belay-test/Cargo.toml` (`belay-core`, `serde_json`, `tempfile`, `rustix-openpty`, `rustix` `fs`) | Create |
| `crates/belay-test/src/{lib,assert,pty}.rs` | Create |
| `crates/belay-test/src/bin/belay-faketool.rs` | Create. A small hand-written tool with `ToolInfo { name: "faketool", env_prefix: "FAKETOOL", human_role: Some("human"), version: env!("CARGO_PKG_VERSION") }` that passes every check with `ok = ["ok"]`, `bad = ["--nope"]`. Started through a symlink named `broken-<check name>` (it reads the file name of its first argument), it breaks that one behavior. `broken-role-format` ignores an agent marker when `--role` names the human role; `broken-role-format-agent` prints JSON for `--role agent` on a terminal. `tests/check.rs` declares the same `ToolInfo` and makes the links in a temporary directory |
| `crates/belay-test/tests/check.rs` | Create. The correct tool passes. Each of the eleven `broken-*` links panics with its check name (`broken-role-format-agent` with `role-format`). `assert_error` and `assert_status` pass and fail on made outputs |

### 9. Packaging and repository

#### `nix/common-args.nix`

`{ pkgs, src, pname }` returns the crane arguments that `mkTool` and the root flake share: `inherit src pname; strictDeps = true; nativeBuildInputs = [ pkgs.clang ]; buildInputs` = `libiconv` on Darwin; on Linux `RUSTFLAGS = "-Clinker=clang -Clink-arg=--ld-path=${pkgs.mold}/bin/mold"`.

Every flake in this plan builds `craneLib = (crane.mkLib pkgs).overrideToolchain (p: p.rust-bin.stable.latest.default)`, with the `rust-overlay` overlay in `pkgs`. This is the dev shell's toolchain, which the `trybuild` `.stderr` files depend on.

#### `nix/mk-tool.nix`

```nix
{ pkgs, craneLib, src, pname, clippyToml, binary ? pname, commonArgs ? { }
, clippyExtraArgs ? "--all-targets -- -D warnings", nextestExtraArgs ? ""
, nativeCheckInputs ? [ ], extraChecks ? { } }
# => { package, skill, checks }
```

* Defaults are `common-args.nix`, overridden by `commonArgs` (`nativeBuildInputs` and `buildInputs` are appended; every other key replaces the default).
* `package`: `buildPackage` with `buildDepsOnly` artifacts and `doCheck = false`.
* `skill`: makes `$out`, runs `<binary> skill > $out/SKILL.md`, then `<binary> skill --check` on it.
* `checks`: `build`, `skill`, `clippy` (`clippyExtraArgs`), `fmt` (`cargoFmt` with the same arguments), `nextest` (`nextestExtraArgs`, `nativeCheckInputs`), `lints`, then `extraChecks`.
* `lints` reads `../crates/belay-cli/lints/clippy.toml` (relative to `mk-tool.nix`) and `clippyToml` with `builtins.fromTOML` and fails with `clippy.toml lacks: <paths>` when an entry path of belay's `disallowed-methods` or `disallowed-macros` is absent. The comparison is `nix/lint-diff.nix { lib, expected, actual } -> [ path ]`, which is `lib.subtractLists actual expected` on the extracted paths. An entry is a plain string or a table with `path`. A missing entry fails the check's build, not evaluation.
* Embedded assets (cairn's `PELE_JS`, `HTMX_JS`) go in `commonArgs`. scree's `test-routes` goes in both extra argument strings and `git` in `nativeCheckInputs`. Herdr mods, dev shells and a tool's module check stay in the tool's flake: a mod derivation substitutes `${package}/bin/<name>` itself and is added to `packages` and `extraChecks`.

#### `nix/mk-service-module.nix`

```nix
{ self, optionName, pname, envPrefix, subcommand, defaultPort, description
, binary ? pname, logName ? optionName, restartSec ? null, path ? (pkgs: [ ]) }
# => a Home Manager module defining services.<optionName>
```

| Part | Value |
|---|---|
| Options | `enable`; `package` (default `self.packages.<system>.default`); `port` (default `defaultPort`); `extraArgs` (list of strings) |
| Command | `<package>/bin/<binary> <subcommand> --port <port>` then `extraArgs` |
| Assertion | Darwin or Linux, message `services.<optionName> supports only macOS (launchd) and Linux (a systemd user service)` |
| Database | `<envPrefix>_DB=<xdg.dataHome>/<pname>/<pname>.db` |
| `PATH` | Only when `path pkgs` is not empty: `makeBinPath` of it, then `:/usr/bin:/bin` (Darwin) or `:/run/current-system/sw/bin:/usr/local/bin:/usr/bin:/bin` (Linux) |
| launchd | `launchd.agents.<optionName>`: `ProgramArguments` list, `RunAtLoad`, `KeepAlive`, `~/Library/Logs/<logName>.log` and `.err.log` |
| systemd | `systemd.user.services.<optionName>`: `ExecStart` one string, each word quoted as `escapeSystemdExecArgs` in nixpkgs `nixos/lib/utils.nix` quotes strings (`builtins.toJSON` after replacing `%` with `%%` and `$` with `$$`); `Restart=always`; `RestartSec` only when set; `Unit.Description`; `WantedBy=default.target` |

scree's arguments: `optionName = "scree-web"`, `pname = "scree"`, `envPrefix = "SCREE"`, `subcommand = "web"`, `defaultPort = 7733`, `description = "scree web server"`, `restartSec = "5"`, `path = pkgs: [ pkgs.git ]`. cairn's: `optionName = pname = "cairn"`, `envPrefix = "CAIRN"`, `subcommand = "serve"`, `defaultPort = 7878`, `description = "cairn review server"`. The check passes a stub set as `self`. Option descriptions are generic; a port can add its own text later.

`nix/checks/service-module.nix` evaluates both argument sets with a stub package, `extraArgs = [ "--bind" "0.0.0.0" ]`, for `x86_64-linux` and `aarch64-darwin` homes (each with `home.username`, `home.homeDirectory` and `home.stateVersion` set). On every host it asserts the cells of the table on the evaluated attributes (`config.systemd.user.services.<name>`, `config.launchd.agents.<name>.config`), which needs no build: cairn has no `RestartSec` and no `PATH`; scree has both. On a Linux host it also evaluates a home for the host system, reads the built file `config.xdg.configFile."systemd/user/<name>.service".source`, asserts exactly one `ExecStart=` line, which holds the port and both extra words, and copies each unit to `$out/<name>.service`. A macOS host skips that part.

#### Root flake and files

New inputs: `crane`, `home-manager` (following `nixpkgs`, used by checks). Outputs: `lib.{mkTool, mkServiceModule}`, `devShells.default` (adds `cargo-release`), `formatter`, and per system the checks below. The root has no binary, so its `build`, `clippy`, `fmt` and `nextest` checks call crane directly (`buildPackage`, `cargoClippy`, `cargoFmt`, `cargoNextest`) with `common-args.nix` (`pname = "belay"`), not `mkTool`.

| Check | Expected |
|---|---|
| `build`, `clippy`, `fmt` | The workspace builds, lints with `-D warnings`, is formatted |
| `nextest` (`git` in `nativeCheckInputs`) | All tests pass |
| `core-deps` | `bash scripts/check-core-deps.sh` and `--self-test` pass in `craneLib.mkCargoDerivation { cargoArtifacts = null; doInstallCargoArtifacts = false; cargoVendorDir = craneLib.vendorCargoDeps { inherit src; }; buildPhaseCargoCommand = "bash scripts/check-core-deps.sh && bash scripts/check-core-deps.sh --self-test"; ... }` (the `...` is `common-args.nix`), so `cargo tree --offline` resolves from the vendored sources |
| `service-module` | As above |
| `mk-tool` | `mkTool` on `nix/checks/fixture` builds, and all its checks pass; `lint-diff` returns the removed entry for a list with one entry taken out |

The root source is a `lib.fileset` of `Cargo.toml`, `Cargo.lock`, `crates/` and `scripts/`. `fixture` is a dependency-free crate with its own workspace, package and binary `fixture`. Its `skill` prints `fixture skill` and a newline; `skill --check <PATH>` exits 0 when the file holds exactly that and 1 otherwise. Its `main` carries `#[allow(clippy::disallowed_methods, clippy::disallowed_macros)]` with a comment giving the reason: it reads arguments and writes output without belay-cli. It holds one `#[test]`, because `cargo nextest` fails in a package without tests. Its `clippy.toml` is a copy of belay's list; clippy accepts the paths into crates it does not depend on.

| File | Change |
|---|---|
| `flake.nix`, `flake.lock` | As above |
| `nix/common-args.nix`, `nix/mk-tool.nix`, `nix/mk-service-module.nix`, `nix/lint-diff.nix`, `nix/checks/service-module.nix`, `nix/checks/mk-tool.nix` | Create |
| `nix/checks/fixture/{Cargo.toml,Cargo.lock,src/main.rs,clippy.toml}` | Create |
| `scripts/check-core-deps.sh` | Create. Fails if `cargo tree -p belay-core -e normal --prefix none --format '{p}'` names `clap`, `axum`, `rmcp` or `tokio`. `--self-test` copies the repository's tracked files to a temporary directory, and for `axum`, then `rmcp`, adds a local empty crate of that name as a dependency of belay-core and expects failure naming it. Runs `cargo tree --offline`, so outside Nix the caller runs `cargo fetch --locked` first |
| `scripts/check-public.sh` | Create. See step 3. `--self-test` builds a temporary repository with one allowed commit (passes), then a commit holding `docs/designs/x.md` (fails), then, in a new repository, a commit whose allowed file names it (fails). It sets the four git identity variables of part 5 and passes `-c init.defaultBranch=main` |
| `crates/belay-cli/tests/inventory/main.rs` | Reword the four comments that cite the plan (above `DIFFERENCES`, `SCREE_RECORDS`, `CAIRN_RECORDS` and the function that compares records with a table), and rename the tests `scree_records_are_the_plan_table` and `cairn_records_are_the_plan_table` to `scree_records_match_the_table` and `cairn_records_match_the_table`, so no public file refers to a private document |
| `.github/workflows/rust-ci.yml`, `rust-audit.yml`, `rust-release.yml`, `ci.yml`, `audit.yml` | Create |

Workflows. Steps and action versions are copied from `scree/.github/workflows/` and `cairn/.github/workflows/`.

| Workflow | Inputs and secrets | Jobs |
|---|---|---|
| `rust-ci.yml` (`workflow_call`) | `flake-dir` (string, `.`), `build` (boolean, true), `os` (JSON list, `["ubuntu-latest","macos-latest"]`), `cachix-name` (string, `jeffutter`). Secret `CACHIX_AUTH_TOKEN`, not required | `check`, matrix over `os`, no fail-fast: checkout, install Nix, Cachix, `nix flake check --accept-flake-config ./<flake-dir>`, then, if `build`, `nix build --accept-flake-config ./<flake-dir>`. belay passes `build: false` for its root, which has no default package |
| `rust-audit.yml` (`workflow_call`) | `working-directory` (string, `.`). No secret | `audit`: checkout, stable toolchain, cache, `rustsec/audit-check@v2` with `token: ${{ github.token }}` and `working-directory`. Declares no `permissions`; the caller grants `contents: read`, `checks: write` |
| `rust-release.yml` (`workflow_call`) | `binary` (string, required), `manifest-dir` (string, `.`), `flake-dir` (string, `.`), `env-command` (string, empty), `publish` (boolean, true), `cachix-name` (string, `jeffutter`). Secret `CACHIX_AUTH_TOKEN`, not required | `publish`, matrix: (`ubuntu-latest`, `linux`, `x86_64-unknown-linux-gnu`, `x86_64`), (`macos-latest`, `macos`, `aarch64-apple-darwin`, `aarch64`). Checkout, Nix, Cachix, `nix build` and `nix flake check` of `flake-dir`; if `env-command` is set, run it with `bash -c` and append its output, `NAME=value` lines, to `$GITHUB_ENV`; stable toolchain with the target; `Swatinem/rust-cache@v2` with `workspaces: <manifest-dir>`; `cargo build --release --locked --target ... --manifest-path <manifest-dir>/Cargo.toml`; in `<manifest-dir>/target/<target>/release`, strip and write `<binary>-<ref name>-<os>-<arch>.tar.gz` (a `/` in the ref name becomes `-`) and `.sha256`; if `publish`, `softprops/action-gh-release@v3`, else `actions/upload-artifact@v4` with `name: <binary>-<os>-<arch>` and both files as `path` (neither tool uploads an artifact today). Declares no `permissions`; the caller grants `contents: write` to publish, `contents: read` otherwise |
| `ci.yml` (push to `main`, pull requests) | Passes only `CACHIX_AUTH_TOKEN`. `permissions: contents: read` | `check`: `./.github/workflows/rust-ci.yml` with `build: false`. `scripts` (both systems): checkout, install Nix, Cachix, `nix develop -c cargo fetch --locked`, `nix develop -c scripts/check-core-deps.sh --self-test`, `nix develop -c scripts/check-public.sh --self-test` |
| `audit.yml` (daily, pushes of `**/Cargo.toml` or `**/Cargo.lock`, pull requests) | `permissions: contents: read, checks: write` | `rust-audit.yml` for `.` |

Reusable workflows get only the secret named. Tools call them by commit hash.

### 10. Sample tool

`examples/sample/` is its own workspace, package `belay-sample`, binary `sample`. `TOOL = ToolInfo { name: "sample", env_prefix: "SAMPLE", human_role: Some("human"), version }`. During step 2 each belay dependency is one line, `belay-<crate> = { path = "../../crates/belay-<crate>" }`. It depends on all of belay-core, cli, skill, sqlite, git, discovery, and belay-test for tests (belay-macros through belay-core). Third-party dependencies are only ones the root workspace already locks, with the same version requirements: `clap` (`derive`, `env`), `serde` (`derive`), `serde_json`, `thiserror`, `tokio` (`rt-multi-thread`, `net`, `signal`, `time`, `macros`); dev `tempfile`.

| Command | Record | Behavior | Result (JSON) |
|---|---|---|---|
| `list` | reads | All notes by name. Text `no notes` when empty | `{"notes":[Note]}` |
| `put <NAME> <BODY\|--body-file PATH> --base <REV>` | writes, needs_dir | `--base` is the revision the caller read, 0 for a new note. Checked in this order inside one write: sealed note: `refused`, "note `a` is sealed"; other revision (a missing note is 0): `conflict`, "note `a` is at revision 1, not 0". Success adds 1 to the revision and stores the caller as author and, as `project_root`, the scope's `root` (the main checkout's root for a linked worktree; `null` outside a repository) | `Note` |
| `seal <NAME>` | writes, human_only | Agent: `refused`, "only the human role may seal a note", checked before the database is opened. Missing: `not_found`, "no note `a`". Sets `sealed`; revision and author stay. Sealing a sealed note succeeds and changes nothing | `Note` |
| `wait <NAME> --after <REV> [--timeout <SECONDS>]` | reads | Async, default 30 seconds. Calls `Database::open` for each check, every 100 ms, until the revision is above `--after`. A missing note is revision 0. Reports to a `&dyn Progress` (`main` passes `NoProgress`). On timeout `note` is the current note or `null` | `{"note":Note\|null,"timed_out":bool}`; status `TimedOut` when true |
| `serve [--port <PORT>]` | local, hidden_from_skill | Port default 7979. Opens the database, claims, binds `127.0.0.1:<port>` (accepts and closes connections), binds the socket, registers SIGINT and SIGTERM, starts the answerer, `emit`s the result once, then blocks until a signal and returns `ExitCode::SUCCESS` without calling `finish` | `{"address","database"}` |
| `status` | reads | Asks discovery only; does not open the database. No server: `not_found`, "no sample server is running for <db>" | `{"address"}` |
| `skill [--check <PATH>]` | local, needs_dir, hidden_from_skill | belay-skill | `Generated` or `SkillCheck` |
| `doctor` | reads, needs_dir | `Diagnostics` with role, format, `Database::report` (no open or migration), `Scope::report`, discovery `report`. A `detect` error fails the command | `Diagnostics` |

`Note` is `{name, body, revision, sealed, author, project_root}`. `project_root` and the `database` of `serve` are lossy strings (part 1). `BODY` is `PositionalText` named `body`, limit 1 MiB. A bare `sample` calls `help_as_usage`. `list`, `put`, `seal`, `wait` and `serve` use `Database::open`, which creates and migrates. `status` and `doctor` do not. `json()` is the compact serialization of each result. Text forms:

| Result | Text |
|---|---|
| `Note` | `<name> (revision <n>)`, with `, sealed` after the number when sealed, then the body on the next line |
| `list` | One `<name> <revision>` line per note, with ` sealed` when sealed; `no notes` when empty |
| `wait` | The `Note` text, or `no note`. When it timed out, a line `timed out` comes before it |
| `serve` | `serving <address> for <database>` |
| `status` | `<address>` |

Schema, the only migration:

```sql
CREATE TABLE notes (
    name TEXT PRIMARY KEY,
    body TEXT NOT NULL,
    revision INTEGER NOT NULL,
    sealed INTEGER NOT NULL DEFAULT 0 CHECK (sealed IN (0, 1)),
    author TEXT NOT NULL,
    project_root TEXT
);
```

`src/logic.rs` holds `Ctx { caller: Caller, cwd: PathBuf, db: PathBuf }`, the result types, `Error`, and `list`, `put`, `seal` and `async fn wait(ctx, input, progress: &dyn Progress)`. It imports no `clap`, belay-cli or belay-skill and nothing from `main.rs`. Its `Error` has `Db` and `Git` (transparent, keeping each category) and `Conflict(String)`, `Refused(String)`, `NotFound(String)`. `src/main.rs` holds the `clap` types deriving `Specs`, `global_args!("SAMPLE", human = "human")`, dispatch and the server, with `#[allow(clippy::disallowed_methods)]` or `disallowed_macros` only where a reason is written. Its `MainError` has `Logic`, `Cli`, `Text`, `Db`, `Git`, `Discovery` and `Skill` (transparent), `NoServer { db }` (`not_found`) and `Server(io::Error)` (`storage`, "cannot run the server": the runtime, listener or signal setup of `serve`).

`skill/template.md` is `# sample`, `{{purpose}}`, `## Long text` with `{{input}}`, `## Command reference` with `{{reference}}`. `skill/purpose.md` says it keeps notes and shows `sample list` and a `sample put plan --base 0 --body-file - <<'EOF'` heredoc. Description: `Keep short notes with sample. A test tool for belay.`

| File | Change |
|---|---|
| `examples/sample/{Cargo.toml,Cargo.lock,clippy.toml,src/main.rs,src/logic.rs,skill/template.md,skill/purpose.md,tests/contract.rs}` | Create. `clippy.toml` is a copy of belay's list |
| `examples/sample/flake.nix`, `flake.lock` | Create. Step 2 form below |
| `scripts/sample-current.sh` | Create. Copies the tracked and untracked, not ignored, files to a temporary directory; replaces `git = "...", rev = "..."` on lines starting `belay-` in the sample's manifest with the path form; fails if a `git =` remains; runs `cargo nextest run` and `cargo clippy --all-targets -- -D warnings` on the sample there, without `--locked`. `--self-test` appends `compile_error!("current");` to the copy's belay-core and expects that failure |
| `scripts/check-lints.sh` | Create. Makes the same copy. First checks that clippy passes, that the sample's `clippy.toml` equals belay's, and that the script's table, which maps each lint path to a one-line call of it, has exactly the entries of belay's `clippy.toml`. Then, for each entry, appends a function making that call and expects clippy to fail naming that path. Any "does not refer to a reachable" warning fails the script |
| `.github/workflows/ci.yml` | Add `sample`: `rust-ci.yml` with `flake-dir: examples/sample`; and `sample-cargo` on both systems: checkout, install Nix, Cachix, then each of these under `nix develop -c`: `cargo build --locked --manifest-path examples/sample/Cargo.toml`, `scripts/sample-current.sh` and `--self-test`, `scripts/check-lints.sh` |
| `.github/workflows/audit.yml` | Add `rust-audit.yml` for `examples/sample` |
| `.github/workflows/release-proof.yml` | Create. Push to `main` and manual, `permissions: contents: read`: `rust-release.yml` with `binary: sample`, `manifest-dir` and `flake-dir: examples/sample`, `publish: false` |

Sample flake, step 2. Inputs `nixpkgs`, `flake-utils`, `rust-overlay`, `crane`, `home-manager` (following `nixpkgs`). It is named as `./examples/sample` from the checkout, never with `path:`, and Nix sees only files git tracks, so `git add` new files before any `nix` command in step 2.

```nix
mkTool = import ../../nix/mk-tool.nix;
tool = mkTool {
  inherit pkgs craneLib;
  src = lib.fileset.toSource { root = ../..;
    fileset = lib.fileset.unions [ ../../Cargo.toml ../../crates ./. ]; };
  pname = "belay-sample"; binary = "sample"; clippyToml = ./clippy.toml;
  nativeCheckInputs = [ pkgs.git ];
  commonArgs = {
    cargoToml = ./Cargo.toml; cargoLock = ./Cargo.lock;
    postUnpack = ''
      cd "$sourceRoot/examples/sample"
      sourceRoot="."
    '';
  };
};
serviceModule = import ../../nix/mk-service-module.nix {
  inherit self;
  optionName = "sample"; pname = "sample"; binary = "sample"; envPrefix = "SAMPLE";
  subcommand = "serve"; defaultPort = 7979; description = "belay sample server";
};
# outputs: packages.default = tool.package, packages.skill = tool.skill,
# homeManagerModules.default = serviceModule,
# checks = tool.checks, plus on Linux checks.service-unit
```

`service-unit` evaluates a Home Manager configuration for the host system with `serviceModule` and `services.sample.{ enable = true; package = tool.package; }`, and copies the built file `config.xdg.configFile."systemd/user/sample.service".source` to `$out/sample.service`.

`tests/contract.rs`, each with a temporary database:

| Case | Commands | Expected |
|---|---|---|
| Binary contract | `check_binary` with `ok = ["list"]`, `bad = ["--nope"]` | Passes |
| Conflict | `put a one --base 0`, then `put a two --base 0` | Second: `assert_error(Conflict)`, exit 5, note unchanged |
| Refusal | `--role agent seal a` | `assert_error(Refused)`, exit 4 |
| Sealed | `put a one --base 0`, `--role human seal a`, then `put a three --base 1` | `seal` exits 0; the last is `Refused` |
| Role records | For each record with `human_only` or `agent_only`, run it with the other role (the test holds a table of role-limited commands with their arguments, and fails if `Specs` has a `human_only` or `agent_only` record that the table lacks) | `Refused` |
| Timeout | `put a one --base 0`, then `wait a --after 1 --timeout 1` | `assert_status(TimedOut)`, exit 7, `timed_out` true |
| Wake | `put a one --base 0`; start `wait a --after 1`; after 300 ms it is still running; `put a two --base 1` | The wait exits 0 with revision 2 |
| Interrupt | `wait a --after 9`, SIGINT | Ends by signal 2. This shows the wiring only; belay-cli's `interrupt.rs` proves the handler |
| Server | `serve --port 0`, read its line; `status`; a second `serve`; `doctor`; SIGTERM | Address matches; second exits 1 `failure`; doctor shows `running` with version; first exits 0 and the socket is gone; `status` then `not_found` |
| Doctor reads only | `doctor` on a missing database | Exit 0, `missing`, no file created |
| Scope | `put` in a temporary git repository (made as in part 5) | `project_root` is its root |
| Skill | `assert_prose_parses`; `--role agent skill` output holds the heading of `seal` and no heading of `serve` | Passes |

### 11. Repository documents

Written last, from the built behavior. None may link to, copy from or name a private document.

| File | Contents |
|---|---|
| `README.md` | What belay is; the crates and what each holds; the sample; how to build and check; link to the two documents below |
| `LICENSE` | MIT, 2026 Jeffery Utter |
| `AGENTS.md` | Build, test and check commands; crate layout and allowed dependencies; the logic, adapter and lint rules; releases |
| `CLAUDE.md` | `@AGENTS.md` |
| `release.toml` | `shared-version = true`, `publish = false`, `push = false`, `tag-name = "v{{version}}"`, `allow-branch = ["main"]` |
| `docs/contract.md` | Exit table; error JSON and text; warnings; result status; role, author and session rules; format rules; text input rules; database path and opening; git scope; discovery protocol; skill file |
| `docs/adopting.md` | Add crates by tag; `main` order; command logic and `Specs`; text types; `Report` and `Render`; copy the lint list; `mkTool`, `mkServiceModule`, `scripts/sample-current.sh` is belay-only; workflows by commit hash and their secrets; `check_binary` and the conflict, refusal, timeout and role tests |
| `docs/adr/0001-adopt-a-shared-library.md` | Context, decision, consequences and the main alternatives (written contract only; test suite and template; one repository; command registry), in new words |

`.gitignore` is unchanged in step 2.

## Step 3: publish, prove, tag

Each line marked **[go-ahead]** is an outward or irreversible action. Ask the author at that moment, even if an earlier one was approved. A script cannot pause, so for the removal script ask before running it.

### Remove the private documents (BEL-1, after step 2 is verified)

Excluded from history: `docs/designs/`, `review-archive/`, `concepts_brief.md`, `design_draft.md` and any root file matching `*_report*.md`.

```sh
set -euo pipefail
shopt -s nullglob
if [[ -n $(git status --porcelain --untracked-files=no -- . ':(exclude)docs/designs') ]]; then
  echo 'commit your changes first: the rewrite resets the work tree'; exit 1
fi
backup=~/belay-private/$(date +%F) && mkdir -p "$backup/files"
private=()
for f in docs/designs review-archive concepts_brief.md design_draft.md *_report*.md; do
  if [[ -e $f ]]; then private+=("$f"); fi
done
cp -a --parents -- "${private[@]}" "$backup/files/"
for f in "${private[@]}"; do diff -r -- "$f" "$backup/files/$f"; done
git bundle create "$backup/before-publish.bundle" --all
# [go-ahead] rewrites every commit; commit links recorded in scree stop matching
nix run nixpkgs#git-filter-repo -- --force --invert-paths \
  --path docs/designs --path review-archive --path concepts_brief.md --path design_draft.md \
  --path-regex '^[^/]*_report[^/]*\.md$'
cp -a "$backup/files/." .
for f in "${private[@]}"; do diff -r -- "$f" "$backup/files/$f"; done
echo '/docs/designs/' >> .gitignore
git add .gitignore && git commit -m "Ignore the local design documents"
```

Run it as one script from the repository root, with GNU `cp`. It stops at the first failed command, so a failed copy stops it before the rewrite.

The script above was run on a scratch copy of the checkout at `15f2397`, before any step 2 file existed, and the body of `scripts/check-public.sh` below failed before the rewrite and passed after it.

Then run `scripts/check-public.sh`. The rewrite removes paths only, so an older version of a public file or a commit message can still match. If the check fails, push nothing: stop and report its output. A further rewrite (`git filter-repo --replace-text` or `--replace-message`) needs the author's go-ahead.

 Afterwards the local `main` is the one canonical branch and becomes `origin/main`. The private documents live, ignored by git, in the same checkout, with the copy in `~/belay-private/`. They have no history from then on.

### `scripts/check-public.sh`

```bash
#!/usr/bin/env bash
set -euo pipefail
# --self-test goes here: it ends with `exit`.
allowed='^(\.envrc|\.gitignore|\.github/.+|Cargo\.(toml|lock)|flake\.(nix|lock)|README\.md|LICENSE|AGENTS\.md|CLAUDE\.md|release\.toml|crates/.+|examples/.+|nix/.+|scripts/.+|docs/contract\.md|docs/adopting\.md|docs/adr/.+)$'
private='docs/designs|review-archive|belay-design|belay-phase|belay-plan|concepts_brief|design_draft|_report[A-Za-z0-9._-]*\.md|/home/jeffutter'
fail=0
# grep exits 1 for "no match"; anything above that is an error and stops the check.
found() { local status=0; "$@" || status=$?; ((status < 2)) || exit "$status"; ((status == 0)); }
revlist=$(git rev-list --all)
[[ -n $revlist ]] || { echo 'no commits to check'; exit 1; }
paths=$(git -c core.quotePath=false log --all -m --no-renames --pretty=format: --name-only | sed '/^$/d' | sort -u)
# An empty list would reach grep as one blank line, which is not an allowed path.
if [[ -n $paths ]] && found grep -Ev "$allowed" <<<"$paths"; then echo 'paths above are not allowed'; fail=1; fi
mapfile -t revs <<<"$revlist"
if found git grep -nIE "$private" "${revs[@]}" -- . ':(exclude).gitignore' ':(exclude)scripts/check-public.sh'; then fail=1; fi
messages=$(git log --all --format=%B)
if found grep -nE "$private" <<<"$messages"; then fail=1; fi
exit $fail
```

It lists what is allowed, so a new private file fails it. It reads every commit of every ref, file contents and messages. A new public path means editing `allowed` on purpose. `--self-test` (part 9) is a block at the marked line. It builds its temporary repositories, runs this same script file with no argument inside each, as a new `bash` process, exits 0 only if the results are pass, fail, fail, and never reaches the code below.

### Publish and prove

| Order | Action | Commands | Expected |
|---|---|---|---|
| 1 (BEL-25) | Check, then publish | `scripts/check-public.sh`; show `git ls-files` to the author and stop if a listed path should not be public; **[go-ahead]** `gh repo create jeffutter/belay --public --source . --remote origin`; run the check again; **[go-ahead]** `git push -u origin main`; **[go-ahead]** `gh secret set CACHIX_AUTH_TOKEN --repo jeffutter/belay` | Check exits 0; `gh repo view jeffutter/belay --json visibility` is `PUBLIC`; CI passes (rerun after the secret) |
| 2 (BEL-26) | Pin the sample | With `R=$(git rev-parse origin/main)`: each `belay-*` line becomes `belay-<crate> = { git = "https://github.com/jeffutter/belay", rev = "<R>" }`; edit `examples/sample/flake.nix`: flake input `belay.url = "github:jeffutter/belay/<R>"`, `mkTool = belay.lib.mkTool`, the module from `belay.lib.mkServiceModule`, `src` a fileset of `./.`, and no `cargoToml`, `cargoLock` or `postUnpack`; `cargo fetch --manifest-path examples/sample/Cargo.toml` (it changes only the lock entries the manifest change needs); `nix flake lock ./examples/sample`; commit the sample's `Cargo.toml`, `Cargo.lock`, `flake.nix` and `flake.lock`; `scripts/check-public.sh`; **[go-ahead]** `git push` | Both lock files name `R` |
| 3 (BEL-26) | Prove | `nix build ./examples/sample`; `nix flake check ./examples/sample`; in a fresh clone with `CARGO_HOME` set to an empty directory, `cargo build --locked --manifest-path examples/sample/Cargo.toml`; `gh run watch` for CI and release proof | All pass; CI passes on Linux and macOS; the release proof uploads two archives and creates no release |
| 4 (BEL-27) | Parity question | Answered by decision D-6: no missing feature has caused trouble; the friction is keeping both tools in step by hand | Nothing is added to the first release |
| 5 (BEL-27) | Tag | `scripts/check-public.sh`; **[go-ahead]** `git tag -a v0.1.0 -m "belay 0.1.0" && git push origin v0.1.0` | `git ls-remote --tags origin` shows `v0.1.0` |

After step 3 the sample's flake and lock test the pinned revision. Current library code is still tested against the sample by `scripts/sample-current.sh` and `scripts/check-lints.sh` in CI, and current `mkTool` by the root `mk-tool` check.

## Verification

Run from the repository root with `SCREE_*`, `CAIRN_*`, `SAMPLE_*` and the agent markers unset where a tool binary runs.

| Check | Command | Expected |
|---|---|---|
| Nix, library | `nix flake check` | Exit 0 |
| Nix, sample | `nix flake check ./examples/sample` | Exit 0 |
| Tests, library | `nix develop -c cargo nextest run` and `nix develop -c cargo test --doc` | All pass |
| Tests, sample | `nix develop -c cargo nextest run --manifest-path examples/sample/Cargo.toml` | All pass |
| Lints | `nix develop -c cargo clippy --all-targets -- -D warnings`, `nix develop -c scripts/check-lints.sh` | Exit 0; every entry made clippy fail |
| Format | `nix develop -c cargo fmt --check`, also with the sample manifest | Exit 0 |
| Current code | `nix develop -c scripts/sample-current.sh` and `--self-test` | Exit 0 both |
| Core dependencies | `nix develop -c scripts/check-core-deps.sh` and `--self-test` | Exit 0 both |
| Publish check | `scripts/check-public.sh --self-test`; after BEL-1, `scripts/check-public.sh` | Exit 0 |
| Drop test | `nix develop -c cargo nextest run -p belay-cli --test inventory --test text`, then `nix develop -c scripts/check-inventory.sh SCREE_BIN CAIRN_BIN` | All pass; 0 mismatches |
| Service unit | `nix build ./examples/sample#checks.<host system>.service-unit` then `systemd-analyze verify --user result/sample.service`, Linux | No refusal |
| macOS | `nix flake check` and `nix flake check ./examples/sample` on the Mac, before publishing; the CI matrix after | Exit 0 |

Phase 1 is done when step 1 passed before step 2 started (BEL-10), every row passes on each system it names (Linux and macOS unless it says Linux), and the sample builds from the git dependency.

## Coverage

### "Open before step 2"

| # | Bullet | Answered in |
|---|---|---|
| 1 | Core, CLI, SQLite, discovery and skill interfaces, exit table text, warnings, signals, `run_async` | Parts 1, 3, 4, 6, 7; decisions 12, 13, 26 |
| 2 | Sample commands, schema, conflict, refusal, timeout, source root in Nix, CI job | Part 10 |
| 3 | Database file name, no `HOME`, read-only opening, migration lock timeout | Part 4; decisions 15, 16 |
| 4 | Discovery bind step, lock file and mode, second-claim message | Part 6 |
| 5 | Skill layout, header spacing, slots, unreadable files | Part 7; decisions 17, 25 |
| 6 | `mkTool` defaults and mod packages; service restart delay, `PATH`, `ExecStart`, assertion | Part 9; decision 20 |
| 7 | Root flake outputs and checks, step 2 dependencies, workflow inputs, documents | Parts 9 and 11, the part tables; decision 14 |
| 8 | File list per crate with test cases and results | Parts 1 to 11 |
| 9 | A format check that can fail; packaging check expectations | Part 8; part 9 check tables; decision 21 |
| 10 | Publishing commands, excluded paths, check before the first push | Step 3 |
| 11 | Sample use of discovery, async, `mkTool`, workflows; testing after the git pin | Part 10; step 3 note; decision 24 |
| 12 | A check for lint list drift | `lints` check in part 9; decision 18 |

### Review findings

The ids come from local, ignored reports: `IR-` the implementation readiness report of phase 1, `CD-` and `ST-` the codebase and style findings in part B of the goldfish review report, `N` the zoom-out review.

| Id | Subject | Answered in |
|---|---|---|
| IR-B5 | Missing types, warnings, signals, exit strings | Parts 1 and 3 |
| IR-B6 | Sample definition | Part 10 |
| IR-B7 | SQLite errors, file name, read-only, lock timeout | Part 4 |
| IR-B8 | Skill types, layout, slots, check output | Part 7 |
| IR-M1 | Root outputs, checks, source filter | Part 9, root flake |
| IR-M2 | Sample flake cannot see `../../crates` | Part 10: it can as a git subdirectory flake (checked), not as `path:` |
| IR-M3 | Service restart delay, `PATH`, `ExecStart`, assertion | Part 9, service generator |
| IR-M5 | Dependency versions and features | Step 2 preamble and each `Cargo.toml` row |
| IR-M6 | Discovery types, bind timing, second claim | Part 6 |
| IR-M7 | Test cases and results; function registered by `setup` | Each part; part 4 |
| IR-M8 | Workflows, documents, sample CI | Parts 9, 10, 11 |
| IR-M10 | Publication procedure, branch, check | Step 3 |
| CD-8 | No `HOME`; read-only opening | Part 4; decision 15 |
| CD-9 | Bind separate from answering; lock | Part 6 |
| CD-10 | Servers and `run_async` | Decision 12; part 3 |
| CD-12 | Restart delay and `PATH` tails | Part 9 |
| CD-13 | `mkTool` build settings and mods | Part 9 |
| CD-14 | Skill header and unreadable files | Part 7; decision 17 |
| CD-15 | Sample source root, CI job, `env-command` | Parts 9 and 10 |
| CD-16 | File entries for git, discovery, test, manifests | Parts 5, 6, 8 |
| CD-19 | Marker check cannot fail on pipes | Part 8, pseudo-terminal and control runs |
| ST-9 | Crate sections without files | Parts 5, 6, 8 |
| ST-10 | Commands for conflict, refusal, timeout | Part 10 test table |
| ST-14 | Expected format results, mod checks, restart setting | Parts 8 and 9 |

### Left over from step 1 and the zoom-out review

| Item | State |
|---|---|
| Zoom-out N1, N4, N6, N7 | Closed by the current phase 1 plan, the design's Migration table and step 1's code |
| N2 | Revisions are updated. cairn's newer-database refusal is still missing in v0.3.0; it is Phase 0 work and decision 6 keeps it from blocking this phase |
| N3 | Closed by decision 13. The cairn Migration row exists |
| N5 | Step 3: allow list, canonical branch, where the documents live |
| N8 | Phase 2 owns the `foreign_key_check` run (design edit on approval). Error text and repair path in part 4 |
| N9 | "Done" is stated once, under Verification |
| Phase 1 plan status "last step 1 fixes not re-reviewed" | Nothing remains: those fixes cover step 1 code, which was built and passed the drop test (BEL-10) |
| scree v0.7.0's Linux unit is refused by systemd | Found while planning. This phase does not change scree. BEL-32 tracks it. The generator does not copy the fault |

## Risks

| Risk | Mitigation |
|---|---|
| A pseudo-terminal is not available in a Nix build, on Linux or macOS | The root `nextest` check in part 9 finds it first. If so, stop and report; do not weaken the check to pipes |
| A host cannot evaluate the other system's home in the service module check | Part 9 finds it. If so, stop and report |
| crane's subdirectory form fails for `fmt` or on macOS | Part 10 and BEL-24 run it. The form was checked on Linux without `fmt` |
| The private documents are lost during the rewrite | Copy and bundle first; BEL-1 checks the copy |
| Publishing exposes a private file | Allow-list check over every commit before each push, and the author's go-ahead |
