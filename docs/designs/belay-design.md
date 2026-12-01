# belay: a shared library for command-line tools used by people and agents

* **Author:** Jeffery Utter
* **Status:** Approved
* **Date:** 2026-11-28

--------------------------------------------------------------------------------

## Overview

belay is a Rust library for command-line tools that both people and coding agents run. It holds the parts that should behave the same in every tool, from caller identity and input handling to results and errors. It also generates the agent skill, which is the instructions file an agent reads to learn a tool. It also holds common supporting code for SQLite, git, finding a running server and packaging.

The first users are scree (a ticket tracker) and cairn (a review tool for documents and diagrams). Tools written later start from belay. notectl, a Markdown vault tool, is not ported by this design, but belay must keep identity optional so notectl can adopt it later.

Domain logic, database schemas, user interfaces and the program entry point stay in each tool. belay supplies parts that a tool calls. It does not run the tool.

## The Problem

An agent that learns one of these tools should be able to predict how the next one behaves. Today it cannot. scree and cairn follow a similar design written twice, and the two copies disagree:

| What an agent meets | Difference today |
|---|---|
| Exit codes | 5 means a conflict in scree and a wait timeout in cairn. 6 means a database error in scree and a conflict in cairn |
| JSON errors | scree and cairn nest the error fields differently |
| Bad command-line flag | scree answers in plain text. cairn picks JSON or text from its environment and whether standard error is a terminal |
| Who is calling | The tools recognize different environment variables as marking an agent, and give the caller a different default role |
| Git repositories | Submodules and separate git directories are scoped differently |

Both tools also share a gap: neither skill shows a safe way to pass Markdown through a shell.

These differences have a cost, and one instruction shows how exit numbers get misused. The maintainer-review skill tells an agent that gets exit 6 from `cairn edit` to run it again without `--base`, the revision check. Exit 6 is cairn's conflict code, so the retry overwrites the revision another writer published. Reusing 6 for a new error would trigger the same retry.

The author also intends to build more tools. Without shared code, each one is likely to repeat this supporting work and add another variation. Shared code alone is not enough, because a tool can skip or misuse it. A test that runs each binary has to check the behavior.

The case against doing this now is recorded here so reviewers can weigh it. Both tools are less than three weeks old and still changing. Reviewers estimated, without measuring, that generic code is a small share of each tool. The author chose to build the library anyway.

The author would drop the library if it could not support the argument patterns the tools need. Phase 1 tests this.

## Goals

1. **One contract.** scree and cairn use the same exit numbers, error codes, JSON error shape, role rule, agent markers, output format choice and git scope rule. Identity (role, author and session) is optional, so a tool such as notectl can use belay without it.
2. **Checked behavior.** Types, lint rules and tests catch the departures listed under Testing. The rest are left to review and are listed there. A test crate runs each tool's binary for the cases that need no setup, and each tool tests its own conflicts, refusals and timeouts with helpers from that crate. All of this runs in the tool's Nix checks.
3. **New tools start from shared parts.** A new tool gets caller identity, input handling, output and errors, skill generation, SQLite setup, git scope, server discovery and packaging without copying them from another tool.
4. **Command logic is independent of the command line.** Each command takes typed input and returns typed output. It does not print, exit, or read standard input, environment variables or the working directory on its own. Checks on input live in types or logic.
5. **Text arrives intact.** Markdown passed through standard input or a file flag is stored byte for byte, except for one trailing newline.
6. **MCP can be added later.** A tool can offer commands over MCP (Model Context Protocol, a way for agents to call tools without a shell) without changing its command logic. The core has no web server or MCP dependency. A throwaway trial after both ports tests this.
7. **Migration compatibility.** After scree and cairn are ported, they still read their existing database rows. Every skill, script and workflow that depends on changed behavior is updated with it.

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

* **Missing parity:** Which features present in one tool and missing from the other have caused trouble? An answer before the end of phase 1 can add to the first release. It does not block phase 1.
* **Measuring speed:** The author wants new tools to be quick to build. This is not a goal of this design, because it has no measure. One proposal is to time the construction of a small sample tool with one read command and one write command.
* **Mac data:** Do the stored project paths on the Mac match the new git scope rule? Only the Linux databases have been checked. Phase 2 answers this.

## Technical Plan (Architecture)

This section describes planned behavior and tests. Names and signatures are illustrative. Nothing here has been compiled or prototyped.

### Crates

belay is one public repository with eight crates, consumed by pinned tag. It also holds a `nix/` folder and reusable GitHub workflows.

| Crate | Contents | May depend on |
|---|---|---|
| `belay-core` | Errors, exit table, result reporting, caller identity, command records, progress | Serialization, error derives and `belay-macros`. No `clap`, `axum`, `rmcp` or `tokio` |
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

* Command logic lives in its own modules, which do not import the command-line modules or `clap`, apart from the one derive below. This boundary is a convention checked in review. Tool tests call logic directly, which shows it works without arguments but does not stop an import. A separate crate can be added later.
* The tool defines `Ctx`. A tool with identity adds belay's caller record (role, author, session) to it. The directory and any database path are separate values.
* A value type that logic uses may derive `clap::ValueEnum`. Logic uses nothing else from `clap`.
* `scree done` finds the commit to link inside its logic, using the directory from `Ctx`.
* Logic does not print, exit, or read standard input, environment variables or the working directory. It may use the database, files named in its input and external programs run in a directory from `Ctx`.
* Dropping an async command cancels it. `belay-cli` runs it on a single-threaded `tokio` runtime and drops it on interrupt.
* Cancellation happens only at an `.await`. Blocking work must be short or moved to a blocking thread. Work already on such a thread runs to completion.
* A `rusqlite` connection cannot be shared between threads. A command that web or MCP servers call must not hold one across an `.await` where the server needs a `Send` future. cairn's wait opens or borrows the connection for each check.
* The shared wait takes a switch for ignoring the caller's own comments. The command line turns it on and the HTTP API leaves it off. The API keeps its 300 second ceiling.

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

On exit 1, a `Findings` status prints a result on standard output and no error. A failure prints an error on standard error.

In cairn, database errors become `storage` or `busy`, other file and socket errors become `storage`, refusals by `get --out` become `refused` (exit 1 to 4) and a taken port stays `failure`. An empty `--project` is a usage error. The HTTP-only code `forbidden` is unchanged.

On the command line a JSON error is `{"error":{"code":"...","message":"..."}}`, and a text error is `error: <message>`. Parse errors use the same form and honor `--json`. cairn's HTTP API keeps its problem+json body and takes the new codes.

### Caller identity

Identity is optional. A tool that declares a human-side role gets it, with the `--role`, `--author` and `--session` flags. A tool that declares none has no such flags and no caller record, and its output format works the same way.

The shared flags come from a macro, such as `belay_cli::global_args!("CAIRN", human = "reviewer")`. It generates an ordinary `clap` struct with the tool's variable names and role values, which the tool flattens into its command line. A tool without identity leaves out the human-side role.

`belay-core` resolves identity from facts an adapter passes in: the role flag, environment values and whether input and output are terminals.

* Role on the command line: `--role`, else `<APP>_ROLE`, else an agent marker means agent, else a terminal on both standard input and output means the tool's human-side role, else agent.
* Markers: `CLAUDECODE`, `AI_AGENT`, `CLAUDE_CODE_ENTRYPOINT`, `PI_CODING_AGENT`.
* Each tool with identity names its human-side role (`human` or `reviewer`).
* An empty environment variable counts as unset.
* The author comes from `--author`, else `<APP>_AUTHOR`, else the role name. cairn drops `CAIRN_AGENT` with no alias.
* The session comes from `--session`, else `<APP>_SESSION`. The command line then falls back to `CLAUDE_CODE_SESSION_ID`. Other adapters must pass session and author with each call.
* Roles guard against mistakes. Any caller can pass `--role`, so they are not a security boundary.
* Accepted risk: an agent that has a terminal and sets no listed marker is recorded in the human-side role. This is new for cairn. A harness without a marker must set `<APP>_ROLE=agent`.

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
* Text from standard input or a file keeps every byte except one trailing newline. It must be UTF-8 and within a limit the tool sets. A trailing newline is `\n` or `\r\n`. Text over the limit is `invalid`. This covers every long text field, including rationale, appended text, options, evidence, abandon reasons and handoffs. Blank checks stay.
* Empty standard input or an empty file is a usage error. An empty inline value reaches the logic.
* Reading standard input from a terminal is a usage error.
* Positional text has a required and an optional form. A title takes an inline value or `-` and has no file flag. Every form accepts values that start with a hyphen, counts toward the one-standard-input rule and can be absent or fail with an error. A repeated form keeps command-line order across inline and file values.
* Logic receives a plain string.

Nothing stops a tool from declaring long text as a plain `String`. Review has to catch that.

### Command records

`#[derive(belay_core::Specs)]` on each command enum generates a record per command. A command without a `#[belay(...)]` attribute fails to build.

```rust
#[derive(Subcommand, belay_core::Specs)]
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
* A variant that holds a subcommand field, such as cairn's `Comment`, needs no record of its own, and the macro descends into it. A command with its own flags and an optional child, such as scree's `web`, has a record on the command and on each child. A group can be hidden from the skill.

### Skill generation

`belay-skill` builds `SKILL.md` from the tool's template and prose files, the `clap` tree, the records and the exit table with the tool's advice for each row.

* The header carries the tool name, description, version and a hash of the body.
* The generated text shows the quoted heredoc form once and says to use file flags for several long fields.
* `--check <path>` compares the installed file byte for byte. A difference or missing file is status `Findings`.
* A test parses every tool command in the prose, including heredoc openers, and fails if it finds none.

### SQLite

* `belay-sqlite` resolves the path from `--db`, `<APP>_DB`, the XDG data directory, then `~/.local/share`.
* Opening runs in this order: set a 5 second busy timeout, refuse a database newer than the binary before any write, run the tool's setup hook (such as cairn's `auto_vacuum`, which must precede WAL), enable write-ahead logging, migrate with foreign keys off, check foreign keys before commit, then enable them. A test upgrades a cairn schema 3 database and keeps every child row.
* `rusqlite_migration` runs each tool's own SQL list and tracks the version in `user_version`, which both tools use today. It refuses a newer database.
* On 2026-11-28 crates.io showed `rusqlite_migration` version 2.9.0, last updated 2026-11-23, with 5.3 million downloads, 1.4 million of them recent.
* `rusqlite_migration` reads the version before its transaction and does not recheck. `belay-sqlite` holds a lock file around migration, and a test runs two upgrades at once.
* Pending steps apply in one transaction. cairn applies one transaction per step today. Phase 1 shows that `rusqlite_migration` supports the foreign key check. If it does not, belay keeps its own migration code.
* A helper runs writes in an immediate transaction. SQLite errors map to `storage` or `busy`.

### Git scope

`belay-git` runs `git` and returns no scope, a root checkout or a linked worktree.

* A submodule is its own project.
* A bare repository has no scope, and without `core.worktree` neither do its linked worktrees, with one exception: a linked worktree of a bare repository at `<dir>/.git` is a linked worktree with root `<dir>`. `<dir>` and the bare directory have no scope.
* With a separate git directory, the main checkout is a root checkout. A linked worktree finds that root through `core.worktree`. Current git does not set the key, and without it the linked worktree has no scope. Tests cover both cases.
* Paths are stored in canonical form. cairn does not canonicalize detected paths today, so stored rows need checking.
* What `--project` means stays with each tool. `--project none` replaces cairn's empty value.

### Server discovery

* The socket is `<db>.sock`, owned through a lock file.
* The server side is a `tokio` task. The client side blocks, with a 2 second timeout and size limits.
* The status reply has belay fields (version, process ID) and the tool's own fields.
* The status commands print what they print today. Only `doctor` shows the version and process ID, and shows "unknown" for an older server.
* Web host and bind checks stay in each tool for now.

### Testing

| Layer | Catches |
|---|---|
| Types: `Report`, error categories, command records | Result types without a declared status, uncategorized errors, commands without records |
| Clippy `disallowed-methods` and `disallowed-macros` in each tool | Listed calls that exit, parse, print, or read the environment, working directory or standard input |
| `belay-test` against the binary | Parse errors, markers and output format, stale skill |
| Tool tests using `belay-test` helpers | Exit codes and shapes for real conflicts, refusals and timeouts |
| CI dependency check | `axum` or `rmcp` in the core, shown to fail on a deliberate violation |
| A tool test that calls each role-limited command with the other role | A role record that disagrees with the logic |

A wrong category, such as `refused` for a conflict, is caught only by a tool's own test.

Review alone covers the import boundary between logic and `clap`, long text declared as a plain `String`, a copy of the lint list that has drifted and calls the list does not name.

### Packaging

belay provides a Nix function for a tool's package, skill output and checks, a user service generator for launchd on macOS and systemd on Linux and reusable CI, audit and release workflows. A first build must show that the git dependency works in Nix, plain `cargo` and CI on Linux and macOS. Tools call the reusable workflows by commit hash.

### Diagnostics

Each tool adds a command, such as `scree doctor`, that reports:

* The resolved role and the rule that chose it, for a tool with identity.
* The output format and the rule that chose it.
* The database path and schema version.
* The git scope.
* The running server's address and version, if any.

`belay-core` defines the report, the other belay crates fill their parts and the tool can add fields. The command reads only: it does not create or migrate a database. It shows the environment of its own run, which may differ from that of an earlier failed call.
The diagnostics value is named `Diagnostics`.

### MCP later

belay builds no MCP code. After both ports, a throwaway trial (phase 6) tests the boundary and compares MCP with the command line. It does not block the library. A later adapter in a tool reads the records, offers only commands marked for MCP, takes the caller's directory where the record requires it, defaults to the agent role set at server start, allows a per-call override guided by the instructions given to the model, which nothing enforces, and maps errors and status from `belay-core`. Accepted risk: a model can act in the human-side role over MCP.

### Migration

The Detailed Implementation Plan uses these phase numbers.

* **Phase 0:** Record installed versions, schema versions and running servers on both machines. Back up databases with SQLite's backup. Capture current output and exit codes. Add the newer-database refusal to cairn and install it everywhere. Remove the retry without `--base` from the maintainer-review skill, so a conflict stops and reports.
* **Phase 1:** Create belay. Express every scree and cairn command with its argument types and command records, and drop the library if they cannot be supported. Pass the packaging proof.
* **Phase 2:** Check stored paths on both machines against the scope rule.
* **Phase 3:** Port scree, without a schema change.
* **Phase 4:** Port cairn, without a schema change.
* **Phase 5:** Update home-manager inputs, skills, workflows and extensions together. On each machine, stop ticket loops, switch, restart manual servers, and reload Herdr mods and agent sessions.
* **Phase 6:** Run the MCP trial.

After each switch, run `skill --check` and compare each running server's version with the installed binary. If a check or a consumer run fails, stop and revert the home-manager commit, rebuild, restart servers and reload sessions. The databases stay in place, since no schema changes. Phase 3 and 4 verification must show that the old binaries read rows written by the new ones. Restore a backup only for damaged data, because it discards later writes.

| Behavior that changes | Tool |
|---|---|
| Database and I/O errors move from exit 6 to 8 | scree |
| Conflict moves from 6 to 5, timeout from 5 to 7, errors nest | cairn |
| A person at a terminal becomes `reviewer` instead of `agent` | cairn |
| `CAIRN_AGENT` becomes `CAIRN_AUTHOR` | cairn |
| Output format ignores the role: piped input with terminal output gives text, and an agent marker gives JSON even with `--role human` | scree |
| Text input is no longer trimmed | scree |
| Submodule scope changes | scree |
| Linked worktrees of a separate git directory have no scope unless `core.worktree` is set, and detected paths are canonicalized | cairn |
| An empty `--project` is replaced by `--project none` | cairn |
| Two more agent markers | scree |
| Database busy moves from exit 1 to 8, and HTTP 500 to 503 | cairn |
| `unexpected` splits into `failure`, `storage` and `busy`, and storage errors move from exit 1 to 8 | cairn |
| `rejected_input` becomes `invalid` | cairn |
| `database` becomes `storage` or `busy` | scree |
| Rejected content moves from `refused` to `invalid`, still exit 4 | scree |
| Parse errors follow the JSON or text error contract | scree |
| `--role agent` on a terminal prints text instead of JSON | scree |
| Pending migrations apply in one transaction instead of one per step | cairn |
| Long text fields gain a size limit | scree |
| Comment text from standard input loses one trailing newline | cairn |
| Refusals by `get --out` move from exit 1 to 4 | cairn |
| `submit -` and `edit -` refuse to read from a terminal | cairn |
| An empty `--db`, `submit` path or `edit` path is rejected when parsed. Today an empty `--db` selects the default database. Callers that can pass one are updated | cairn |
| A `--db`, `submit` path or `edit` path that is not UTF-8 is accepted. Today each is a usage error (exit 2) | cairn |
| An empty `CAIRN_PROJECT` counts as unset, so a project is detected. `CAIRN_PROJECT=none` disables detection | cairn |
| A database with an existing foreign key violation fails to upgrade and is left unchanged | scree, cairn |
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
| Help changes: the shared flags have new help text and flags are listed in a new order. In scree, the `REASON`, `CRITERION`, `BODY`, `QUESTION` and `decision answer` `TEXT` positionals gain help, and the `edit --title` help starts "Ticket title" instead of "New title". In cairn, the `submit PATH` help says "html Bundle" instead of "an html Bundle" | scree, cairn |

Files that depend on these include `~/.config/home-manager/modules/home/languages/ai/skills/maintainer-review/references/cairn.md` (retries without the revision check on exit 6), the scree ticket skills and loop workflows, the `ralph-scree` and `talus` extensions, both Herdr mods, cairn's `skill/workflow.md` and HTTP API clients, and both tools' skill prose and tests.

## Alternatives Considered

### Alternative A: A written contract and fixes in each tool, with no library

* **Pros**: Cheapest. It forces the behavior decisions.
* **Cons**: The tools can drift again without checks, and each new tool repeats the supporting code.
* **Reason for Rejection**: Separate fixes leave two copies to keep in sync by hand. A library keeps behavior in sync and interface patterns consistent.

### Alternative B: A black-box test suite and a project template, alone or ahead of a library

* **Pros**: Tests real binaries. A template adds no code coupling. Suite-first would settle behavior before code moves.
* **Cons**: Copied code drifts outside tested behavior. The hybrid form adds a template to maintain beside the crates.
* **Reason for Rejection**: A suite or template leaves copied code in each tool, which can drift outside the tested behavior. A library keeps behavior and interface patterns in one place. The hybrid also adds a template to maintain.

### Alternative C: One repository holding the library and the tools

* **Pros**: No version skew between library and tools.
* **Cons**: Releases are coupled.
* **Reason for Rejection**: Coupled releases. Each tool upgrades from a pinned tag on its own schedule.

### Alternative D: One command trait serving every interface, with a registry

* **Pros**: Command line, web, MCP and remote clients would come from one definition.
* **Cons**: Process commands, local files, git context, blocking waits and rules written in `clap` do not fit one input type. Only notectl needs several interfaces today.
* **Reason for Rejection**: Process commands, local files, git context, blocking waits and `clap` rules do not fit one input type, and only notectl needs several interfaces. Records that nothing executes through cover the shared facts.

### Alternative E: A remote API for scree and cairn

* **Pros**: Callers without a shell could use the tools.
* **Cons**: Needs authentication and another interface to maintain.
* **Reason for Rejection**: It adds authentication and another interface, and no caller needs one beyond the web interfaces.

### Alternative F: MCP in the core, or every command offered by default

* **Pros**: MCP works without per-command work.
* **Cons**: Widens what a caller may do, depends on the server's directory and adds a network write path.
* **Reason for Rejection**: It widens what a caller may do, depends on the server's directory and adds a network write path.

### Alternative G: MCP limited to the agent role, or calls that can only lower the server's role

* **Pros**: A model could not take the human-side role.
* **Cons**: Acting as a human would need no MCP, or a second server.
* **Reason for Rejection**: Acting as a human would need no MCP or a second server. The command line has the same weakness, so the risk is accepted.

### Alternative H: Separate git scoping rules in each tool

* **Pros**: No stored rows change.
* **Cons**: Tools keep behaving differently for submodules and separate git directories.
* **Reason for Rejection**: Tools would keep differing on submodules and separate git directories. The stored paths on Linux are unaffected, and phase 2 checks both machines.

### Alternative I: Other ways to pass long text: MCP, one JSON input file, or `@path`

* **Pros**: MCP avoids the shell. A JSON file carries several fields. `@path` is short.
* **Cons**: MCP is not planned. JSON needs Markdown escaped by hand (inferred to be error-prone, not tested). A comment can start with `@`.
* **Reason for Rejection**: Standard input and file flags cover the need. MCP is not planned, JSON needs Markdown escaped by hand (inferred to be error-prone, not tested) and a comment can start with `@`.

### Alternative J: graphql-document-utils as a first user

* **Pros**: A fourth design check, with the most developed error listing.
* **Cons**: Needs raw documents, input loaded on demand and its own skill layout.
* **Reason for Rejection**: It needs raw documents, input loaded on demand and its own skill layout, which no first-release tool needs.

### Choices within the plan

| Rejected option | Chosen instead | Gain given up | Deciding drawback |
|---|---|---|---|
| Fewer crates, with one supporting crate and optional features | One crate per concern | Fewer manifests | A catch-all crate whose merged features let logic use `clap` unnoticed |
| Command records in a separate table | Derive macro | Plain data, no macro | A renamed or forgotten command is found only by a test |
| Command records attached to `clap` | Derive macro | Names written once | Needs an unstable `clap` feature, and a forgotten record is found only by a test |
| Result wrapper type | `Report` trait | Status visible in the signature | Every result is wrapped, and fields collect on one type |
| Result side channel | `Report` trait | Could also carry progress | Status is absent from signatures and can be ignored |
| Result trait with defaults | No defaults | Less code for simple results | A forgotten timeout status compiles and exits 0 |
| Full Rust test harness | Binary checks and helpers | Forces a case for each contract row | Causing real conflicts and timeouts through it is awkward |
| Case files | Binary checks and helpers | Shows a case for each contract row | Causing real conflicts and timeouts through them is awkward |
| Hidden test commands in the binary | Binary checks and helpers | No per-tool setup | Tests belay's code and a different build, not real commands |
| belay's own migration code | `rusqlite_migration` | scree's code already rechecks the version under the lock | belay would maintain it. The chosen library instead costs an added lock file |
| Discovery server on threads | `tokio` task | No `tokio` dependency | cairn changes, and `tokio` is already accepted |
| Both discovery server kinds | `tokio` task | A choice per tool | Two versions to keep alike |
| A single-check loop | Opt-in async | Logic stays synchronous | Poor fit for long work |
| Blocking logic with a cancel signal | Opt-in async | Logic stays synchronous | A forgotten signal check prevents cancellation |
| Every command async | Opt-in async | One kind of command | Large changes to scree, and hidden blocking calls |
| Two declared text fields | `TextArg` type | Plain `clap` | A forgotten file flag compiles |
| An attribute macro for text fields | `TextArg` type | The least code in each tool | Rewritten types give confusing errors |
| Role-based output format | Marker-based format | Role and format agree | An agent passing the human role gets text, and a person piping input gets JSON |
| `CAIRN_AGENT` alias | One `<APP>_AUTHOR` name | Existing settings keep working | Alias rules to carry, while dependents can be updated together |
| A variable name per tool | One `<APP>_AUTHOR` name | No rename | Names differ by tool |
| Separate logic crate | Module boundary | The build enforces the boundary | More restructuring now. The boundary can change later |
| Optional `clap` feature | Module boundary | CI enforces the boundary | Mistakes show only in CI |
| Debug flag | Diagnostic command | Reports the failing call | Needs a rerun of writes |
| No diagnostics | Diagnostic command | Costs nothing | Problems are found by reading code |
| MCP check on the sample tool in phase 1 | Trial after the ports | Finds a bad boundary early | Throwaway work on a sample that is simpler than real commands |
| No MCP trial | Trial after the ports | Costs nothing | The MCP goal stays unproven |
| Identity required in every tool | Optional identity | One configuration to build and test | A tool such as notectl would carry unused roles |

## Risks and Mitigations

| Risk | Effect | Mitigation | How it shows |
|---|---|---|---|
| The library cannot express an argument pattern a tool needs | The library is dropped | In phase 1, express every scree and cairn command with the belay argument types and command records before tagging | A command that needs a workaround |
| A port or machine switch fails | A tool or its dependents stop working | Rollback in Migration. No schema change | Phase 5 verification |
| An old skill runs against a new binary | The old cairn text reads conflict (5) as a wait timeout | Skills and binaries change in one commit. Agent sessions are reloaded | `skill --check` after the switch |
| The belay API is wrong because nothing was prototyped and both tools still change | Rework and new tags during the ports | The sample tool in phase 1. File lists are checked again before each port | Port branches need belay changes |
| Tools pin different belay tags | The contract differs between tools | Both tools move to a new contract tag in the same home-manager commit | Compare the pinned tags |
| A public repository supplies workflows that run with repository secrets | A changed tag runs other code in a tool's CI | Pin reusable workflows by commit hash and pass only the secrets each needs | Review of pin changes |
| A later MCP adapter runs logic that reads files named by the caller | A caller reaches files outside its project | Commands are hidden from MCP unless opted in. File inputs need their own review before opt-in | Adapter review |
| A caller takes the human-side role | Agent work is recorded as human work, or a human-only command runs | Roles are not a security boundary. See Caller identity | Role and reason in `doctor` |
| Another local user or process reaches the discovery socket | It reads server status or poses as a server | The socket sits beside the database and relies on file permissions. Replies have size limits and a 2 second timeout | Discovery tests |
| Many writers contend for one database | Commands fail after the 5 second timeout | Short write transactions and the `busy` code | `busy` errors |
| Large text input | Memory use or oversized rows | Each text field has a limit set by the tool | `invalid` error |

## Detailed Implementation Plan

Work happens in phase order. Before each phase, write a plan for it against the current code, with every file to create, change or delete, and review that plan for implementation readiness. [Plan notes](belay-plan-notes.md) hold an earlier file-level draft and its open review findings. The draft is input, and parts of it are wrong.

| Phase | Work | Done when |
|---|---|---|
| 0 | Remove the retry without `--base` from maintainer-review: on a conflict (exit 6 today), stop and report. Add the newer-database refusal to cairn, release it and update the home-manager pin. On each machine record versions, schema versions and running servers. Back up both databases. On a copy of each database, save output and exit codes for `submit`, `comment list --wait`, `list`, `done` and `reorder` under `~/belay-baseline/<host>/<tool>/` | The skill is rebuilt, the refusal is installed on both machines and the captures exist |
| 1 | Step 1: list every command in current scree and cairn and express each with belay text types and records. A command that needs a workaround stops the project for a decision. Step 2: build the crates and the sample. Step 3: publish after the author's go-ahead, prove the git dependency, then tag | Step 1 passes before step 2 starts. Checks pass on Linux and macOS, and the sample builds from the git dependency |
| 2 | Compare every stored path on both machines with the new scope rule, read-only. A path that no longer exists is reported and does not block. Run `PRAGMA foreign_key_check` on both machines' databases (phase 1 decision 9) | No existing path differs, or a migration is decided |
| 3 | Port scree without a schema change. Dependents change in phase 5 | Old binaries read rows written by new ones. Contract, role and prose tests pass |
| 4 | Port cairn without a schema change, from the schema current at that time. Set the maintainer-review conflict code to 5 in phase 5 | As phase 3, plus the wait tests |
| 5 | Release both tools. Change home-manager in one commit, then switch each machine as under Migration | `skill --check` passes, server versions match and each consumer run meets its expected result, written in the phase plan |
| 6 | MCP trial on unmerged branches: scree `done` and cairn `submit` | Logic files are unchanged. Success, validation failure and missing directory match for both in value, error code and status. Refusal and role override match for `done`. The five tasks per tool are written down before they run |

Phase 1 format test cases:

| Flags and environment | Streams | Format |
|---|---|---|
| `--json` | terminal | JSON |
| `<APP>_FORMAT=text`, agent marker | terminal | text |
| agent marker | terminal | JSON |
| `--role` human side, agent marker | terminal | JSON |
| `--role agent`, no marker | terminal | text |
| no marker | piped input, terminal output | text |

Every phase runs `nix flake check`, `cargo nextest run` and clippy with the shared list. For each listed call, add it once on purpose and see clippy fail. `scripts/check-core-deps.sh --self-test` guards the dependency rule. Each observed behavior difference must appear in the Migration table. New decision records take the next free number.

--------------------------------------------------------------------------------

*Drafted with EGM*
