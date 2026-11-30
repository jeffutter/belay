# belay: a shared library for command-line tools used by people and agents

* **Author:** Jeffery Utter
* **Status:** Draft
* **Date:** 2026-11-28

--------------------------------------------------------------------------------

## Overview

belay is a Rust library for command-line tools that both people and coding agents run. It holds the parts that should behave the same in every tool, from caller identity and input handling to results and errors. It also generates the agent skill, which is the instructions file an agent reads to learn a tool. It also holds common supporting code for SQLite, git, finding a running server and packaging.

The first users are scree (a ticket tracker) and cairn (a review tool for documents and diagrams). Tools written later start from belay. notectl, a Markdown vault tool, is not ported by this design, but belay must not rule it out.

Domain logic, database schemas, user interfaces and the program entry point stay in each tool. belay supplies parts that a tool calls. It does not run the tool.

## The Problem

An agent that learns one of these tools should be able to predict how the next one behaves. Today it cannot. scree and cairn follow a similar design written twice, and the two copies disagree:

| What an agent meets | Difference today |
|---|---|
| Exit codes | 5 means a conflict in scree and a wait timeout in cairn. 6 means a database error in scree and a conflict in cairn |
| JSON errors | scree and cairn nest the error fields differently |
| Bad command-line flag | scree answers in plain text. cairn answers in JSON or text depending on the terminal |
| Who is calling | The tools recognize different environment variables as marking an agent, and give the caller a different default role |
| Git repositories | Submodules and separate git directories are scoped differently |
| Long text input | The skills of scree and cairn do not show a safe way to pass Markdown through a shell |

These differences have a cost. One installed skill tells an agent to retry a cairn edit without its revision check on exit 6. Any renumbering that ignores that instruction can overwrite someone's work.

The author also intends to build more tools. Without shared code, each one repeats this supporting work and adds another variation. Shared code alone is not enough, because a tool can skip or misuse it. A test that runs each binary has to check the behavior.

The case against doing this now is recorded here so reviewers can weigh it. Both tools are less than three weeks old and still changing. Reviewers estimated, without measuring, that generic code is a small share of each tool. The author chose to build the library anyway.

## Goals

1. **One contract.** scree and cairn use the same exit numbers, error codes, JSON error shape, role rule, agent markers, output format choice and git scope rule. Identity (role, author and session) is optional, so a tool such as notectl can use belay without it.
2. **Checked behavior.** Departures from the contract are caught. belay's types and lint rules prevent most of them. A test crate runs each tool's binary for the cases that need no setup, and each tool tests its own conflicts, refusals and timeouts with helpers from that crate. All of this runs in the tool's Nix checks.
3. **New tools start from shared parts.** A new tool gets caller identity, input handling, output and errors, skill generation, SQLite setup, git scope, server discovery and packaging without copying them from another tool.
4. **Command logic is independent of the command line.** Each command takes typed input and returns typed output. It does not print, exit, or read standard input, environment variables or the working directory on its own. Checks on input live in types or logic.
5. **Text arrives intact.** Markdown passed through standard input or a file flag is stored byte for byte, except for one trailing newline.
6. **MCP can be added later.** A tool can offer commands over MCP (Model Context Protocol, a way for agents to call tools without a shell) without changing its command logic. The core has no web server or MCP dependency. A throwaway trial after both ports tests this.
7. **Safe migration.** After scree and cairn are ported, they still read their existing database rows. Every skill, script and workflow that depends on changed behavior is updated with it.

## Non-Goals

* A remote API beyond the web interfaces the tools already have.
* A shared command trait or a registry that runs commands. Commands may declare descriptive records that nothing executes through.
* MCP inside the core, or any command offered over MCP without being opted in.
* A job system. A long-running command waits for its work.
* Database schemas, domain logic, web pages, terminal interfaces and Herdr mods. These stay in each tool.
* Porting notectl or graphql-document-utils.
* Features for tools that do not exist yet.
* Languages other than Rust, and systems other than macOS and Linux.

## Open Questions

* **Missing parity:** Which features present in one tool and missing from the other have caused trouble? The answer sets the scope of the first release.
* **Measuring speed:** The goal of building new tools quickly has no measure. One proposal is to time the construction of a small sample tool with one read command and one write command.
* **Mac data:** Do the stored project paths on the Mac match the new git scope rule? Only the Linux databases have been checked.

## Technical Plan (Architecture)

Names and signatures in this section are illustrative. Nothing here has been compiled or prototyped.

### Crates

belay is one public repository with eight crates, consumed by pinned tag. It also holds a `nix/` folder and reusable GitHub workflows.

| Crate | Contents | May depend on |
|---|---|---|
| `belay-core` | Errors, exit table, result reporting, caller identity, command records, progress | Serialization only. No `clap`, `axum`, `rmcp` or `tokio` |
| `belay-macros` | `Specs` and `Report` derives | Macro libraries |
| `belay-cli` | Parsing, global flags, text arguments, output, exit codes | `core`, `clap`, `tokio` |
| `belay-skill` | Skill generation and `--check` | `core`, `clap` |
| `belay-sqlite` | Opening, migration, write transactions, database path | `core`, `rusqlite`, `rusqlite_migration` |
| `belay-git` | Repository detection and scope | `core` |
| `belay-discovery` | Finding a running server | `core`, `tokio` |
| `belay-test` | Binary checks and assertion helpers | Used by tests only |

`belay-sqlite` re-exports `rusqlite`, so a tool and belay use one version.

```mermaid
flowchart LR
    A[Agent or person] --> P[belay-cli: parse, resolve text and caller]
    P --> D[Tool's own dispatch]
    D --> L[Tool's command logic]
    L --> S[belay-sqlite, belay-git]
    L --> R[Result or Error]
    R --> O[belay-cli: print and exit code]
    P -.types.-> C[belay-core]
    R -.types.-> C
```

Dispatch stays in the tool. A tool's `main` calls `belay-cli` to parse, matches on its own command type, builds its context, calls its logic and hands the result back to `belay-cli` to print.

### Command logic

An ordinary command is a plain function. Only long-running commands are async, and each opts in.

```rust
fn done(ctx: &Ctx, input: Done) -> Result<Ticket, Error>;
async fn wait(ctx: &Ctx, input: Wait, progress: &dyn Progress) -> Result<Comments, Error>;
```

* Command logic lives in its own modules, which do not import `clap` or the command-line modules. This boundary is a convention checked in review. Tool tests call logic directly, which shows it works without arguments but does not stop an import. A separate crate can be added later.
* The tool defines `Ctx`. A tool with identity adds belay's caller record (role, author, session) to it. The directory and any database path are separate values.
* Logic does not print, exit, or read standard input, environment variables or the working directory. It may use the database, files named in its input and external programs run in a directory from `Ctx`.
* Dropping an async command cancels it. `belay-cli` runs it on a single-threaded `tokio` runtime and drops it on interrupt.
* Cancellation happens only at an `.await`. Blocking work must be short or moved to a blocking thread. Work already on such a thread runs to completion.
* A `rusqlite` connection cannot be shared between threads. A command that web or MCP servers call must not hold one across an `.await` where the server needs a movable future. cairn's wait opens or borrows the connection for each check.

### Results

Every result type states its status and warnings. The trait has no defaults.

```rust
trait Report {
    fn status(&self) -> Status;        // Done, TimedOut, Findings
    fn warnings(&self) -> &[Warning];
}
```

* `#[derive(Report)]` with `#[report(done)]` covers results that are always done and have no warnings.
* A second trait in `belay-core` gives the text form of a result. A raw result type (file bytes, a bare URL, Mermaid text) prints as is.
* Success and result status go to standard output. Warnings and errors go to standard error. A closed output pipe ends the program without a crash.

### Errors and exit codes

Each tool maps its errors to a belay category and keeps its own messages and causes.

| Exit | Code | Meaning | HTTP |
|---|---|---|---|
| 0 | none | Success | 200 |
| 1 | `failure` | Unexpected error, or status `Findings` (which prints a result) | 500 for errors |
| 2 | `usage` | Malformed command line or request | 400 |
| 3 | `not_found` | Missing target or no running server | 404 |
| 4 | `invalid` | Content rejected | 422 |
| 4 | `refused` | A rule forbids the action | 422 |
| 5 | `conflict` | Another writer got there first | 409 |
| 6 | retired | Never assigned | |
| 7 | none | Status `TimedOut`, which prints a result | 200 |
| 8 | `storage` | Database, schema or file system error | 500 |
| 8 | `busy` | Database stayed locked past the timeout | 503 |

On the command line a JSON error is `{"error":{"code":"...","message":"..."}}`, and a text error is `error: <message>`. Parse errors use the same form and honor `--json`. cairn's HTTP API keeps its problem+json body and takes the new codes.

### Caller identity

Identity is optional. A tool that declares a human-side role gets it, with the `--role`, `--author` and `--session` flags. A tool that declares none has no such flags and no caller record, and its output format works the same way.

`belay-core` resolves identity from facts an adapter passes in: the role flag, environment values and whether input and output are terminals.

* Role on the command line: `--role`, else an agent marker means agent, else a terminal on both standard input and output means the tool's human-side role, else agent.
* Markers: `CLAUDECODE`, `AI_AGENT`, `CLAUDE_CODE_ENTRYPOINT`, `PI_CODING_AGENT`.
* Each tool with identity names its human-side role (`human` or `reviewer`).
* An empty environment variable counts as unset.
* The author comes from `--author`, else `<APP>_AUTHOR`, else the role name. cairn drops `CAIRN_AGENT` with no alias.
* The command line falls back to `CLAUDE_CODE_SESSION_ID`. Other adapters must pass session and author with each call.
* Roles guard against mistakes. Any caller can pass `--role`, so they are not a security boundary.

### Output format

The first rule that applies decides:

1. `--json` or `--text`. Passing both is a usage error.
2. `<APP>_FORMAT`, set to `json` or `text`.
3. An agent marker is set: JSON.
4. Text when the stream is a terminal, JSON otherwise. Results look at standard output and errors at standard error.

The role has no effect on the format. An agent whose program sets no marker, running with a terminal, gets text even with `--role agent`.

### Text input

A long text field uses `TextArg`, which adds both `--name` and `--name-file` through `clap`'s argument traits. One line declares each name.

```rust
#[command(flatten)]
description: TextArg<Description>,
```

* Exactly one source is allowed. `-` reads standard input, which one argument per call may use.
* Text from standard input or a file keeps every byte except one trailing newline. It must be UTF-8 and within a limit the tool sets.
* Empty standard input or an empty file is a usage error. An empty inline value reaches the logic.
* Reading standard input from a terminal is a usage error.
* Repeated and positional text need their own forms. A repeated form keeps command-line order across inline and file values.
* Logic receives a plain string.

Nothing stops a tool from declaring long text as a plain `String`. Review has to catch that.

### Command records

`#[derive(belay::Specs)]` on each command enum generates a record per command. A command without a `#[belay(...)]` attribute fails to build.

```rust
#[derive(Subcommand, belay::Specs)]
enum Command {
    #[belay(writes, needs_dir)]
    Done { id: String },
    #[command(subcommand)]
    Dep(DepCommand),
    #[belay(local)]
    Tui,
}
```

* Fields: MCP exposure (off unless stated), allowed roles, needs a directory, writes data, shown in the skill (on unless stated), local process command.
* Nothing runs commands through the records. A role in a record describes the rule, and the command logic enforces it.
* The macro must derive the same command names as `clap`. It supports only the naming forms the tools use, rejects others at build time and is tested against the real command tree.
* Records live on the command-line enum, so a later MCP adapter depends on the tool's command-line crate.

### Skill generation

`belay-skill` builds `SKILL.md` from the tool's template and prose files, the `clap` tree, the records and the exit table with the tool's advice for each row.

* The header carries the tool name, description, version and a hash of the body.
* The generated text shows the quoted heredoc form once and says to use file flags for several long fields.
* `--check <path>` compares the installed file byte for byte. A difference or missing file is status `Findings`.
* A test parses every tool command in the prose, including heredoc openers, and fails if it finds none.

### SQLite

* `belay-sqlite` resolves the path from `--db`, `<APP>_DB`, the XDG data directory, then `~/.local/share`.
* It sets a 5 second busy timeout, write-ahead logging and foreign keys. A tool adds its own settings, such as cairn's `auto_vacuum`, before migration.
* `rusqlite_migration` runs each tool's own SQL list and tracks the version in `user_version`, which both tools use today. It refuses a newer database.
* The library reads the version before its transaction and does not recheck. `belay-sqlite` holds a lock file around migration, and a test runs two upgrades at once.
* Pending steps apply in one transaction. cairn applies one transaction per step today.
* A helper runs writes in an immediate transaction. SQLite errors map to `storage` or `busy`.

### Git scope

`belay-git` runs `git` and returns no scope, a root checkout or a linked worktree.

* A submodule is its own project.
* A bare repository has no scope.
* A separate git directory resolves through `core.worktree`.
* Paths are stored in canonical form. cairn does not canonicalize detected paths today, so stored rows need checking.
* What `--project` means stays with each tool. `--project none` replaces cairn's empty value.

### Server discovery

* The socket is `<db>.sock`, owned through a lock file.
* The server side is a `tokio` task. The client side blocks, with a 2 second timeout and size limits.
* The status reply has belay fields (version, process ID) and the tool's own fields.
* Web host and bind checks stay in each tool for now.

### Testing

| Layer | Catches |
|---|---|
| Types: `Report`, error categories, command records | Unanswered status, uncategorized errors, commands without records |
| Clippy `disallowed-methods` and `disallowed-macros` in each tool | Direct exits, direct parsing and direct printing |
| `belay-test` against the binary | Parse errors, markers and output format, stale skill |
| Tool tests using `belay-test` helpers | Exit codes and shapes for real conflicts, refusals and timeouts |
| CI dependency check | `axum` or `rmcp` in the core, shown to fail on a deliberate violation |

A wrong category, such as `refused` for a conflict, is caught only by a tool's own test.

### Packaging

belay provides a Nix function for a tool's package, skill output and checks, a launchd module generator for macOS and reusable CI, audit and release workflows. A first build must show that the git dependency works in Nix, plain `cargo` and CI on Linux and macOS.

### Diagnostics

Each tool adds a command, such as `scree doctor`, that reports:

* The resolved role and the rule that chose it, for a tool with identity.
* The output format and the rule that chose it.
* The database path and schema version.
* The git scope.
* The running server's address and version, if any.

`belay-core` defines the report, the other belay crates fill their parts and the tool can add fields. The command reads only: it does not create or migrate a database. It shows the environment of its own run, which may differ from that of an earlier failed call.

### MCP later

belay builds no MCP code. After both ports, a throwaway trial (phase 6) tests the boundary and compares MCP with the command line. It does not block the library. A later adapter in a tool reads the records, offers only commands marked for MCP, takes the caller's directory where the record requires it, defaults to the agent role set at server start, allows a per-call override guided by instructions, and maps errors and status from `belay-core`. Accepted risk: a model can act in the human-side role over MCP.

### Migration

1. Record installed versions, schema versions and running servers on both machines. Back up databases with SQLite's backup. Capture current output and exit codes.
2. Add the newer-database refusal to cairn and install it everywhere.
3. Create belay and pass the packaging proof.
4. Check stored paths on both machines against the scope rule.
5. Port scree, without a schema change.
6. Port cairn, without a schema change.
7. Update home-manager inputs, skills, workflows and extensions together.
8. On each machine, stop ticket loops, switch, restart manual servers, and reload Herdr mods and agent sessions.

| Behavior that changes | Tool |
|---|---|
| Database and I/O errors move from exit 6 to 8 | scree |
| Conflict moves from 6 to 5, timeout from 5 to 7, errors nest | cairn |
| A person at a terminal becomes `reviewer` instead of `agent` | cairn |
| `CAIRN_AGENT` becomes `CAIRN_AUTHOR` | cairn |
| Output format ignores the role: piped input with terminal output gives text, and an agent marker gives JSON even with `--role human` | scree |
| Text input is no longer trimmed | scree |
| Submodule scope changes | scree |
| Separate git directories resolve differently, and detected paths are canonicalized | cairn |
| An empty `--project` is replaced by `--project none` | cairn |
| Two more agent markers | scree |

Files that depend on these include `maintainer-review/references/cairn.md` (retries without the revision check on exit 6), the scree ticket skills and loop workflows, the `ralph-scree` and `talus` extensions, both Herdr mods and both tools' skill prose and tests.

## Alternatives Considered

### Alternative A: A written contract and fixes in each tool, with no library

* **Pros**: Cheapest. It forces the behavior decisions.
* **Cons**: The tools drift again without checks, and each new tool repeats the supporting code.
* **Reason for Rejection**: Rejected by author: wants the library.

### Alternative B: A black-box test suite and a project template, alone or ahead of a library

* **Pros**: Tests real binaries. A template adds no code coupling. Suite-first would settle behavior before code moves.
* **Cons**: Copied code drifts outside tested behavior. The hybrid form adds a template to maintain beside the crates.
* **Reason for Rejection**: Rejected by author in favor of the library.

### Alternative C: One repository holding the library and the tools

* **Pros**: No version skew between library and tools.
* **Cons**: Releases are coupled.
* **Reason for Rejection**: Rejected by author: tools consume the library from git.

### Alternative D: One command trait serving every interface, with a registry

* **Pros**: Command line, web, MCP and remote clients would come from one definition.
* **Cons**: Process commands, local files, git context, blocking waits and rules written in `clap` do not fit one input type. Only notectl needs several interfaces today.
* **Reason for Rejection**: Rejected by author's agreed scope. Records that nothing executes through are used instead.

### Alternative E: A remote API for scree and cairn

* **Pros**: Callers without a shell could use the tools.
* **Cons**: Needs authentication and another interface to maintain.
* **Reason for Rejection**: Rejected by author: not expected beyond the existing web interfaces.

### Alternative F: MCP in the core, or every command offered by default

* **Pros**: MCP works without per-command work.
* **Cons**: Widens what a caller may do, depends on the server's directory and adds a network write path.
* **Reason for Rejection**: Rejected by author: commands are hidden unless opted in.

### Alternative G: MCP limited to the agent role, or calls that can only lower the server's role

* **Pros**: A model could not take the human-side role.
* **Cons**: Acting as a human would need no MCP, or a second server.
* **Reason for Rejection**: Rejected by author: either role is allowed, guided by instructions, since the command line has the same weakness. The risk is accepted.

### Alternative H: Separate git scoping rules in each tool

* **Pros**: No stored rows change.
* **Cons**: Tools keep behaving differently for submodules and separate git directories.
* **Reason for Rejection**: Rejected by author: one rule, since neither tool is thought to be used with submodules.

### Alternative I: Other ways to pass long text: MCP, one JSON input file, or `@path`

* **Pros**: MCP avoids the shell. A JSON file carries several fields. `@path` is short.
* **Cons**: MCP is not planned. JSON needs Markdown escaped by hand (inferred to be error-prone, not tested). A comment can start with `@`.
* **Reason for Rejection**: Rejected in discussion with the author: standard input and file flags cover the need.

### Alternative J: graphql-document-utils as a first user

* **Pros**: A fourth design check, with the most developed error listing.
* **Cons**: Needs raw documents, input loaded on demand and its own skill layout.
* **Reason for Rejection**: Rejected by author for now.

### Choices within the plan

| Alternative | Pros | Cons | Reason for rejection |
|---|---|---|---|
| Layered crates, or one crate with features | Fewer manifests | A catch-all crate, or merged features that let logic use `clap` unnoticed | Rejected by author: chose one crate per concern. No further reason was recorded. |
| Command records in a separate table | Plain data, no macro | A renamed or forgotten command is found only by a test | Rejected by author: wants the type safety of the macro. |
| Command records attached to `clap` | Names written once | Needs an unstable `clap` feature, and a forgotten record is found only by a test | Rejected by author: wants the type safety of the macro. |
| Result wrapper type | Status visible in the signature | Every result is wrapped, and fields collect on one type | Rejected by author: chose the trait. No further reason was recorded. |
| Result side channel | Could also carry progress | Status is absent from signatures and can be ignored | Rejected by author: meant to choose the trait. |
| Result trait with defaults | Less code for simple results | A forgotten timeout status compiles and exits 0 | Rejected by author: chose no defaults. No further reason was recorded. |
| Full Rust test harness, or case files | Forces or shows a case for each contract row | Causing real conflicts and timeouts through them is awkward | Rejected by author: these seemed difficult to test real code through. |
| Hidden test commands in the binary | No per-tool setup | Tests belay's code and a different build, not real commands | Rejected by author: seemed difficult to test real code through. |
| belay's own migration code | Existing scree code rechecks the version under the lock | belay maintains it | Rejected by author: use `rusqlite_migration` if it is widely used and recently updated, which it is. |
| Discovery server on threads, or both kinds | No `tokio` dependency, or a choice per tool | cairn changes, or two versions to keep alike | Rejected by author: depending on `tokio` is fine. |
| A single-check loop, or blocking logic with a cancel signal | Logic stays synchronous | Poor fit for long work, or a forgotten signal check prevents cancellation | Rejected by author: chose async. No further reason was recorded. |
| Every command async | One kind of command | Large changes to scree, and hidden blocking calls | Rejected by author: long commands only, opt-in. |
| Two declared text fields, or an attribute macro | Plain `clap`, or the least code in each tool | A forgotten file flag compiles, or rewritten types give confusing errors | Rejected by author: chose the argument type. No further reason was recorded. |
| Role-based output format | Role and format agree | An agent passing the human role gets text, and a person piping input gets JSON | Rejected by author: chose marker-based. No further reason was recorded. |
| `CAIRN_AGENT` alias, or a variable name per tool | Existing settings keep working | Alias rules to carry, or names that differ by tool | Rejected by author: one `_AUTHOR` name. Dependents can be updated together. |
| Separate logic crate, or an optional `clap` feature | The build or CI enforces the boundary | More restructuring, or mistakes that show only in CI | Rejected by author for now: a module boundary can be changed later. |
| Debug flag, or no diagnostics | Reports the failing call, or costs nothing | Needs a rerun of writes, or leaves problems to code reading | Rejected by author: chose a command. No further reason was recorded. |
| An MCP check on the sample tool during phase 1, or no trial | Finds a bad boundary before the ports, or costs nothing | Two pieces of throwaway work on simple commands, or an unproven goal | Rejected by author: trial after the ports. No further reason was recorded. |
| Identity required in every tool | One configuration to build and test | A tool such as notectl would carry unused roles | Rejected by author: identity is optional. No further reason was recorded. |

## Detailed Implementation Plan

Work happens in the order of the phases below. belay is complete and tagged before either port starts. Paths in phase 1 are relative to the belay repository (today `~/src/human-ai-cli`), in phase 3 to `~/src/scree`, in phase 4 to `~/src/cairn` and in phase 5 to `~/.config/home-manager`. The file lists reflect scree 0.5.0 and cairn 0.2.1. Check them again before each port.

### Phase 0: prepare

1. On both machines, record `scree --version`, `cairn --version`, `PRAGMA user_version` of both databases and any running `serve` or `web` processes. Back up each database with `sqlite3 <db> ".backup <copy>"`.
2. In each tool, save standard output, standard error and exit code for `cairn submit`, `cairn comment list --wait`, `scree done` and `scree reorder`, in success and failure cases, for comparison after the port.
3. **`cairn/src/db.rs`** (modify): refuse a database whose `user_version` exceeds 3, before any pragma or migration writes. Add a test. Release cairn and install it everywhere.

### Phase 1: belay

#### Repository files (create)

| File | Contents and reason |
|---|---|
| `Cargo.toml` | Workspace of the eight crates. Shared version `0.1.0`, edition 2024, `license = "MIT"`, shared dependency versions: `clap` 4.6, `rusqlite` 0.43 (bundled), `rusqlite_migration` 2.9, `serde`, `serde_json`, `thiserror` 2, `sha2` 0.11, `tokio` 1, `syn`, `quote`, `proc-macro2`; tests: `trybuild`, `assert_cmd`, `insta`, `tempfile` |
| `Cargo.lock` | Generated |
| `LICENSE` | MIT |
| `README.md` | What belay is, how a tool adopts it, the contract tables |
| `docs/contract.md` | Exit, error, identity, format, text input and scope rules. The single written source |
| `docs/adopting.md` | Steps for a new tool, including the clippy list and flake wiring |
| `AGENTS.md`, `CLAUDE.md` | Build and test commands and the design rules |
| `.gitignore` | `target`, `result`, editor swap files |
| `flake.nix`, `flake.lock`, `.envrc` | Dev shell (stable Rust, nextest, clippy, rustfmt, cargo-release), checks, and `lib` exports from `nix/` |
| `release.toml` | One shared version, tag `v{{version}}`, `publish = false` |
| `nix/mk-tool.nix` | `mkTool { pkgs, crane, src, pname, commonArgs ? {}, nextestArgs ? "", nativeCheckInputs ? [] }` returning `package`, `skill` (runs `skill` then `skill --check`) and `checks` (build, clippy, fmt, nextest) |
| `nix/mk-launchd-module.nix` | `mkLaunchdModule { self, service, pname, subcommand, defaultPort, description, extraEnvironment ? pkgs: {} }`. Options `enable`, `package`, `port`, `extraArgs`. Sets `<APP>_DB` and logs. Asserts macOS |
| `.github/workflows/ci.yml` | belay's own CI: `nix flake check` on Linux and macOS, the dependency check and the consumer proof |
| `.github/workflows/audit.yml` | belay's own audit |
| `.github/workflows/rust-ci.yml`, `rust-audit.yml`, `rust-release.yml` | Reusable workflows copied from the tools' current ones. `rust-release.yml` takes an optional `env-command` input that writes build variables, for cairn's embedded assets |
| `scripts/check-core-deps.sh` | Fails if `cargo tree -p belay-core -e normal` lists `clap`, `axum`, `rmcp` or `tokio`. `--self-test` adds a violation in a temporary copy and expects failure |

Each crate has a `Cargo.toml` with only the dependencies in the crate table.

#### `belay-core` (create, under `crates/belay-core/`)

| File | API and behavior |
|---|---|
| `src/lib.rs` | Re-exports, including the `Specs` and `Report` derives from `belay-macros` |
| `src/error.rs` | `enum Category { Failure, Usage, NotFound, Invalid, Refused, Conflict, Storage, Busy }` with `code()`, `exit()`, `http_status()`. `trait Categorize: std::error::Error { fn category(&self) -> Category; }`. `ErrorBody { code, message }` serialized as `{"error":{...}}`. The message includes the cause chain |
| `src/exit.rs` | `EXIT_TABLE`: rows of number, code strings, default meaning, default advice. Includes 6 as retired and 7 as timeout |
| `src/report.rs` | `enum Status { Done, TimedOut, Findings }` (exit 0, 7, 1). `struct Warning(String)`. `trait Report` with `status` and `warnings`, no defaults |
| `src/render.rs` | `trait Render { fn text(&self, style: &Style) -> String; fn raw(&self) -> Option<&[u8]>; }`. `Style { color: bool }`. No defaults. `raw` returning bytes means they are written unchanged in both formats |
| `src/identity.rs` | `ToolInfo { name, env_prefix, human_role: Option, version }`. `enum Role { Agent, Human }`; `label(tool)` returns `agent` or the tool's name. `AGENT_MARKERS`. `Facts { role_flag, author_flag, session_flag, env, stdin_tty, stdout_tty, claude_session_fallback: bool }`. `resolve(tool, facts) -> Option<Caller { role, role_reason, author, session, session_explicit }>`, `None` when the tool declares no human role. Empty strings are unset |
| `src/format.rs` | `decide(json, text, tool, env, is_tty) -> Result<(Format, Reason), Error>`, the four rules |
| `src/spec.rs` | `CommandSpec { path, mcp, roles: RolesAllowed (Any, HumanOnly, AgentOnly), needs_dir, writes, in_skill, local }`. `trait Specs { fn specs(prefix) -> Vec<CommandSpec>; }` |
| `src/progress.rs` | `trait Progress: Send + Sync { fn report(&self, done: u64, total: Option<u64>, message: &str); }` and `NoProgress` |
| `src/diagnostics.rs` | `Report` value: role and reason, format and reason, database path, schema version, scope, server, plus tool fields. Implements `Report`, `Render`, `Serialize` |
| `tests/contract.rs` | Table tests for exits, role resolution and format rules, including the six format situations discussed in planning |

#### `belay-macros` (create, under `crates/belay-macros/`)

| File | API and behavior |
|---|---|
| `src/lib.rs` | `#[proc_macro_derive(Specs, attributes(belay))]` and `#[proc_macro_derive(Report, attributes(report))]` |
| `src/specs.rs` | Every variant needs `#[belay(...)]` or `#[command(subcommand)]`. Keys: `mcp`, `writes`, `reads`, `needs_dir`, `human_only`, `agent_only`, `hidden_from_skill`, `local`. At least one of `reads`, `writes` or `local`. Default: no MCP, shown in skill. Names: kebab case, `#[command(name = "...")]`. Any other `clap` naming attribute (`rename_all`, `flatten`, aliases as names) is a compile error |
| `src/report.rs` | Only `#[report(done)]`: status `Done`, no warnings. A derive without it is a compile error |
| `tests/specs.rs` | Compares generated paths with the walked `clap` tree, including nested enums and optional subcommands |
| `tests/ui.rs`, `tests/ui/*.rs`, `tests/ui/*.stderr` | `trybuild` cases: missing attribute, unsupported naming, derive without `report(done)` |

#### `belay-cli` (create, under `crates/belay-cli/`)

| File | API and behavior |
|---|---|
| `src/lib.rs` | `Cli<T>`: built from `ToolInfo`. The tool's `main` calls `parse::<Args>()`, then `finish(result, warnings)` to get an `ExitCode` |
| `src/parse.rs` | Removes empty `<APP>_*` variables before threads start, parses with `try_parse`, turns parse errors into `usage` errors in the decided format, reading `--json` and `--text` from raw arguments. Help and version exit 0 |
| `src/global.rs` | Two groups to flatten, with `<APP>_` variables: `GlobalArgs` (`--db`, `--json`, `--text`) and `IdentityArgs` (`--role`, taking `agent` or the tool's human name, `--author`, `--session`). `facts()` gathers environment and terminal state |
| `src/text.rs` | `trait TextName { const NAME; const HELP; const LIMIT: u64; }` with a `text_name!` macro. `TextArg<N>` (flag pair, optional), `PositionalText<N>` (positional or `--name-file`, exactly one), `RepeatedText<N>` (ordered by argument index). `resolve(&mut Stdin) -> String` applies every input rule. A second `-` is a usage error |
| `src/output.rs` | `finish`: prints value as JSON or text or raw, warnings as `warning: <message>` on standard error, errors in contract form, exit from category or status. Broken pipe ends quietly |
| `src/run_async.rs` | Runs a future on a current-thread runtime; interrupt drops it and the process then ends by the interrupt signal, which adds no exit number to the contract |
| `src/lints/clippy.toml` | The list each tool copies: `std::process::exit`, `clap::Parser::parse`, `std::env::var`, `std::env::var_os`, `std::env::current_dir`, `std::io::stdin`, `print!`, `println!`, `eprint!`, `eprintln!`. Adapters and server logging carry `#[allow]` with a reason |
| `tests/no_identity.rs` | A test tool without identity: no identity flags, and format and parse errors still follow the contract. The sample tool covers the case with identity |
| `tests/text.rs`, `tests/output.rs`, `tests/parse.rs` | Input rules with backticks, `$()`, both quote types, nested fences and a non-UTF-8 case; exits and shapes; parse errors |

#### `belay-skill`, `belay-sqlite`, `belay-git`, `belay-discovery`, `belay-test` (create)

| File | API and behavior |
|---|---|
| `crates/belay-skill/src/lib.rs` | `Skill { tool, description, template, slots, command, specs, advice }`; `generate()`; `check(path) -> SkillCheck` (status `Findings` when stale). Frontmatter: `name`, `description`, `<name>_version`, `hash`; one blank line after it |
| `crates/belay-skill/src/reference.rs` | Command reference from the `clap` tree: global flags, each shown command with usage, help, values, defaults and variables, then the exit table |
| `crates/belay-skill/src/template.rs` | Single-pass `{{slot}}` fill; unknown or unused slot is an error. A built-in `input` slot holds the heredoc guidance |
| `crates/belay-skill/src/testing.rs` | `assert_prose_parses(skill)`: reads `<name> ...` lines in fences, indented blocks and heredoc openers, parses each, fails on zero |
| `crates/belay-skill/tests/skill.rs` | Snapshot, check, slots and prose cases |
| `crates/belay-sqlite/src/lib.rs` | Re-exports `rusqlite`. `resolve_path(tool, flag, env)`. `Database { path, migrations, before_migrate: fn }`; `open()`; `open_read_only()`; `schema_version()`; `write(conn, f)`; `Error` implementing `Categorize` (`Busy` for locked, else `Storage`, newer schema `Storage`) |
| `crates/belay-sqlite/src/migrate.rs` | Exclusive lock on `<db>.migrate.lock`, then `to_latest`. Skips the lock when already current |
| `crates/belay-sqlite/tests/migrate.rs` | Fresh, upgrade from each version, newer refused, two processes upgrading a non-repeatable step at once |
| `crates/belay-git/src/lib.rs` | `enum Scope { None, Checkout { root }, Worktree { root, worktree } }`; `detect(dir)`; canonical paths. Starts from `scree/src/scope.rs`, with submodules as projects |
| `crates/belay-git/tests/scope.rs` | Submodule, bare, separate git directory, linked worktree, linked worktree of a submodule, symlinked path |
| `crates/belay-discovery/src/lib.rs` | `Status<T> { version, pid, #[serde(flatten)] app: T }`; `Claim::acquire(db)`; `Claim::serve(status) -> future`; blocking `query::<T>(db)`. Limits 64 and 4096 bytes, 2 seconds. Starts from `cairn/src/control.rs` |
| `crates/belay-discovery/tests/discovery.rs` | Second server refused, stale socket replaced, non-socket left alone, oversized and stalled peers |
| `crates/belay-test/src/lib.rs` | `check_binary(Binary { path, tool, missing_flag_command })`, which works for tools with or without identity: parse error shape and exit 2, format under each marker, `--json` and `--text`, `skill --check` on stale and current files. Scrubs inherited variables |
| `crates/belay-test/src/assert.rs` | `assert_error(output, category)`, `assert_status(output, status)` |
| `examples/sample/Cargo.toml`, `src/main.rs`, `skill/template.md`, `skill/purpose.md`, `tests/contract.rs`, `flake.nix`, `flake.lock`, `clippy.toml` | A two-command tool (one read, one write) that uses every crate. It consumes belay by git revision in its flake to prove Nix, plain `cargo` and CI builds |

Phase 1 ends when checks pass on Linux and macOS, the sample builds from the git dependency, the repository is public on GitHub as `jeffutter/belay` and `v0.1.0` is tagged. Creating and pushing the public repository needs the author's go-ahead at that time.

### Phase 2: check stored paths

On both machines, run `belay-git` detection over every stored `root_path`, `worktree_path`, `project_root` and `worktree`, read-only. If any stored value differs from the new result, stop and decide how to migrate it before porting.

### Phase 3: port scree (on a branch, no schema change)

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Add belay crates by tag; take `rusqlite` from `belay-sqlite`; drop `sha2` |
| `clippy.toml` (create) | belay's list |
| `src/main.rs` | Use `belay_cli`: parse, build caller and context, finish. Remove the empty-variable code and `unsafe` |
| `src/lib.rs` | Dispatch builds input types, resolves text arguments and calls logic. Remove `Outcome`, `text_arg`, `check_single_stdin`, `emit`. Add `doctor`. `Done` head lookup stays in the adapter and passes commit links in. Bare command keeps help with exit 2 |
| `src/cli.rs` | Flatten `GlobalArgs` and `IdentityArgs`; derive `Specs` on every command enum (`decision answer` is `human_only`; `tui`, `web`, `skill` are `local`); use `TextArg` types for description, plan, handoff, evidence, rationale, `PositionalText` for comment body, abandon reason, criterion, question and answer, `RepeatedText` for criteria and options; title keeps inline and `-`. Limit 1 MiB. Remove `Status`, `ForWho`, `NewStatus` |
| `src/types.rs` (create) | `Status`, `ForWho`, `NewStatus`, `Place`, `ScopeSelection`, `ListQuery`, `NextQuery` without `clap` |
| `src/ticket.rs`, `src/decision.rs` | Take the new types. Stop trimming stored title, criterion, comment, question and answer text; keep blank checks. Map each error to `Invalid` (self-references, unusable paths) or `Refused` (all other rules) |
| `src/sweep.rs` | Take `ScopeSelection`; return warnings instead of printing; sweep result implements `Report` (`Findings` when unclean) |
| `src/actions.rs`, `src/project.rs`, `src/graph.rs`, `src/watch.rs` | New types, error variants and caller record. Graph Mermaid output becomes a raw result |
| `src/model.rs` | Implement `Report` (`report(done)`) on result types |
| `src/output.rs` | Keep text renderers as `Render` implementations; remove format decision and JSON helper |
| `src/error.rs` | Add `Invalid`; implement `Categorize`; split database errors into storage and busy; remove the local exit table |
| `src/identity.rs` | Replace with `ToolInfo` (`scree`, `SCREE`, `human`) and a thin wrapper over belay's caller |
| `src/db.rs` | Keep the seven migrations as a `belay_sqlite::Database`; delete path and migration code |
| `src/scope.rs` | Keep `head`, `resolve_commit`, `for_write`; use `belay_git::detect` |
| `src/skill.rs` | Supply template, slots, omissions through records and advice to `belay-skill` |
| `src/tui/mod.rs`, `effects.rs`, `state.rs`, `view.rs`, `theme.rs` | Import types from `types.rs`; use caller record and new errors |
| `src/web/mod.rs` | Force the human role as today; serve discovery as a task |
| `src/web/control.rs` | Reduce to the status fields (`port`, `url`) and calls to `belay-discovery` |
| `src/web/error.rs` | Statuses and codes from `Category`; busy stays 503 |
| `src/web/handlers.rs`, `create.rs`, `config.rs`, `guard.rs`, `sse.rs`, `state.rs`, `scope.rs`, `test_routes.rs` | New types and error variants; `#[allow]` on server logging |
| `src/web/pages/board.rs`, `create.rs`, `decisions.rs`, `graph.rs`, `ledger.rs`, `list.rs`, `ticket.rs`, `src/web/view/mod.rs`, `layout.rs`, `picker.rs` | Imports of moved types and errors |
| `tests/common/mod.rs` | Scrub all four markers; use `belay-test` helpers |
| `tests/cli.rs`, `commits.rs`, `criteria.rs`, `decisions.rs`, `dependencies.rs`, `graph.rs`, `lifecycle.rs`, `ordering.rs`, `scope.rs`, `skill.rs`, `spawn.rs`, `stale.rs`, `statuses.rs`, `subtasks.rs`, `sweep.rs`, `web.rs`, `web_live.rs` | Update for exit 8, `invalid`, format rules, untrimmed text, new types and submodule scope |
| `tests/contract.rs` (create) | `check_binary` plus a real conflict and refusal |
| `tests/golden.rs`, `tests/golden/*` | Regenerate only where output changed; review the diff |
| `src/snapshots/*skill*.snap`, `src/tui/snapshots/*.snap` | Skill snapshot changes; TUI snapshots must not change |
| `skill/template.md`, `purpose.md`, `workflow.md`, `scoping.md`, `output.md`, `human-tickets.md` | Add the input slot; replace quoted multi-line examples with heredocs and file flags; state format and exit rules |
| `herdr/scree/mods/scree/main.js`, `scree.test.mjs` | Handle `invalid`, `storage`, `busy`; parse errors are now JSON |
| `herdr/README.md`, `herdr/scree/RECIPE.md` | Same contract notes |
| `flake.nix`, `flake.lock` | Use `mkTool` and `mkLaunchdModule`; keep the Herdr mod and demo shell |
| `nix/home-module.nix` | Call the generator, keeping `services.scree-web`, port 7733 and the git `PATH` |
| `.github/workflows/ci.yml`, `audit.yml`, `cd.yml` | Call the reusable workflows at the belay tag |
| `README.md`, `AGENTS.md`, `GLOSSARY.md`, `docs/cli.md`, `docs/skill.md`, `docs/architecture.md`, `docs/data-model.md`, `docs/tui.md`, `docs/web-ui.md`, `docs/adr/0004-web-server-contract.md`, `docs/adr/0005-find-the-web-server-through-a-unix-socket.md`, `demo/seed.sh` | Update behavior, module map and examples |
| `docs/adr/0006-adopt-belay.md` (create) | Record the decision and behavior changes |
| `demo/env.sh` | Unset the two added agent markers so recordings behave the same. Check each `demo/scenes/*.tape` that relies on output format |

Expected unchanged in scree: `src/migrations/*.sql`, `src/tui/markdown.rs`, `terminal.rs`, `widgets.rs`, `src/web/assets.rs`, `src/web/assets/*`, `src/web/view/components.rs`, `graph_svg.rs`, `markdown.rs`, `ticket_row.rs`, the other documents and Herdr mod files. If the compiler requires an import change in one, make only that change.

### Phase 4: port cairn (on a branch, no schema change)

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `clippy.toml` (create) | As for scree; drop `sha2` only if nothing besides the skill uses it |
| `src/main.rs`, `src/lib.rs` | Use `belay_cli`; move `submit` inference and scoping into `artifact.rs` behind a typed source (bytes, file or directory); adapter reads stdin and the directory; `view` and `get` raw output; add `doctor`; wait runs through `run_async` |
| `src/cli.rs` | `GlobalArgs`, `IdentityArgs`, `Specs`, `PositionalText` for the comment body (limit 64 KiB). `--project none`; remove `Role`, `Context`, `parse` |
| `src/context.rs` (create) | `Ctx` holding the caller record, database path and project |
| `src/types.rs` (create) | Value types that logic took from `cli.rs`, including line ranges, without `clap` |
| `src/artifact.rs`, `src/comments.rs` | Take `Ctx`; `comments::wait` becomes async, opens or borrows a connection per check and holds none across `.await` |
| `src/bundle.rs`, `diagram.rs`, `embeds.rs`, `ids.rs`, `kind.rs`, `limits.rs`, `sections.rs` | Use `Invalid` in place of `Rejected` and the new error type |
| `src/error.rs` | `Invalid`, `Refused`, `Storage`, `Busy`; implement `Categorize`; delete local exit table |
| `src/output.rs` | `Render` and `Report` implementations; delete format code |
| `src/api.rs` | New codes in problem+json; role parsing through belay; replace the separate wait loop with the async logic, keeping its 300 second ceiling |
| `src/ui.rs` | Build the reviewer `Ctx`; use new errors |
| `src/ui/app.js` | Update any code string it compares |
| `src/serve.rs`, `src/control.rs` | Status fields `ui`, `content`, `ui_port`, `content_port` over `belay-discovery` |
| `src/db.rs` | Three schema constants as migrations; `auto_vacuum` and `synchronous` in `before_migrate`; replace the test that only this module opens connections with one that only this module and `belay-sqlite` do |
| `src/config.rs` (delete) | Path resolution moves to `belay-sqlite` |
| `src/scope.rs` | Keep selection and filters; use `belay_git::detect` |
| `src/skill.rs` | Supply parts to `belay-skill` |
| `build.rs` | No change expected; confirm after the Nix switch |
| `tests/cli.rs`, `tests/embeds.rs`, `tests/contract.rs` (create) | Exits 5, 7, 8; nested errors; `CAIRN_AUTHOR`; terminal role; real conflict, refusal and timeout; wait cancellation |
| `src/snapshots/cairn__skill__tests__full_output_snapshot.snap` | Regenerate and review |
| `skill/template.md`, `purpose.md`, `workflow.md`, `serve.md`, `kinds.md`, `embeds.md`, `sections.md` | Input slot, exits 5 and 7, format text, heredocs |
| `herdr/cairn/mods/cairn/main.js`, `herdr/cairn/RECIPE.md`, `herdr/README.md` | Nested errors; `CAIRN_AUTHOR` comment |
| `flake.nix`, `flake.lock`, `nix/home-module.nix` | Generators, keeping `services.cairn`, port 7878 and embedded asset variables |
| `release.toml`, `.github/workflows/ci.yml`, `audit.yml`, `cd.yml` | Reusable workflows; keep version replacements |
| `README.md`, `AGENTS.md`, `GLOSSARY.md`, `docs/README.md`, `docs/cli.md`, `docs/api.md`, `docs/openapi.json`, `docs/skill.md`, `docs/architecture.md`, `docs/data-model.md`, `docs/web-ui.md`, `docs/adr/0009-find-the-server-through-a-unix-socket.md` | Update contract text; regenerate OpenAPI |
| `docs/adr/0010-adopt-belay.md` (create) | Record the decision and behavior changes |

Expected unchanged in cairn: `src/ui/style.css`, `herdr/cairn/mods/cairn/mod.json`, `placement.test.mjs`, ADRs 0001 to 0008 and `docs/agents/issue-tracker.md`.

### Phase 5: release and update dependents

Release both tools, then change home-manager in one commit.

| File | Change |
|---|---|
| `flake.nix`, `flake.lock` | New scree and cairn tags |
| `modules/home/languages/ai/skills/maintainer-review/references/cairn.md` | On exit 5, run `cairn get`, compare, then retry with the new `--base`. Never drop `--base`. Correct the timeout note to exit 7 |
| `modules/home/languages/ai/skills/scree-execute/SKILL.md`, `scree-planner/SKILL.md` | Heredocs or file flags for multi-line text; exit 8 |
| `modules/home/languages/ai/workflows/ralph-scree-loop.js`, `talus-loop.js` | Same input and format notes |
| `modules/home/languages/ai/pi-extensions/ralph-scree/index.ts` | Prompt text and error handling for the new codes |
| `modules/home/languages/ai/pi-extensions/talus/index.ts`, `talus/README.md`, `workflows/talus/talus-claude.sh` | Verify every call passes `--json` where output is parsed; change only what fails |
| `modules/home/languages/ai.nix`, `modules/home/darwin.nix` | Expected unchanged; confirm by building |

Then, on each machine: stop ticket loops, run `~/bin/rebuild`, restart manual servers and reload Herdr mods and agent sessions.

### Phase 6: MCP trial

Runs after both tools are ported and released. The code lives on a branch named `mcp-trial` in each tool and is not merged.

| File | Change |
|---|---|
| `scree/Cargo.toml`, `scree/examples/mcp_trial.rs` (trial branch) | `rmcp` as a development dependency. A stdio server that offers `done`, reusing logic, records and error categories |
| `cairn/Cargo.toml`, `cairn/examples/mcp_trial.rs` (trial branch) | The same for `submit` |
| belay `docs/mcp-trial.md` (create, merged) | Results and the decision whether to build MCP adapters |

* **Passes if:** command logic files have no changes on the trial branches; MCP and command-line results match for success, a validation failure, a refusal, each role including a per-call override, and a missing directory.
* **Comparison:** five fixed agent tasks per tool, each run through the command line and through MCP, counting usage errors, retries, mishandled errors and damaged Markdown. Because each tool offers one command in the trial, each task's other steps use the command line in both runs.
* **If it fails:** record which boundary was wrong and open follow-up work in belay.

### Verification Plan

* **Build:** `nix flake check` in belay, scree, cairn and the sample, on Linux and macOS.
* **Unit and contract tests:** `cargo nextest run` in each repository, including `check_binary` and the real conflict, refusal and timeout cases.
* **Lint:** `cargo clippy --all-targets -- -D warnings` with the shared list. For each listed call, add it once on purpose and see clippy fail.
* **Dependency boundary:** `scripts/check-core-deps.sh` and its `--self-test`.
* **Upgrade:** open copies of the backed-up databases with the new binaries; compare row counts and `list` output with the saved captures. Check old binaries still open them.
* **Behavior:** compare the phase 0 captures; every difference must appear in the behavior change table.
* **Consumers:** run one ticket through `ralph-scree-loop`, one `talus` start, one maintainer-review publish with a stale base, and each Herdr mod write.
* **Skill:** `skill --check` passes on the installed files; read both snapshot diffs.

--------------------------------------------------------------------------------

*Drafted with EGM*
