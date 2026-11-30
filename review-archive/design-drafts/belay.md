# belay: a shared library for command-line tools used by people and agents

* **Author:** Jeffery Utter
* **Date:** 2026-11-28

## Overview

scree, cairn and notectl are tools that people and coding agents both use. The author wants them, and later tools, to behave the same way toward an agent, and does not want to rebuild the same supporting code for each one.

**Working hypothesis.** A Rust library, consumed from git on macOS and Linux, gives these tools one agent-facing contract (commands, inputs, output, errors, roles, skill generation) and common plumbing (SQLite, git scope, server discovery, packaging). Breaking changes are acceptable because dependents are updated together. MCP (Model Context Protocol, a way for agents to call tools without a shell) can be added later without rewriting command logic.

**Success, as stated.** New tools can be built quickly and stay consistent. No measure has been named. A possible next tool, an explainer video builder, does not exist yet and sets no requirements.

**Status after review.** The author chose a library, `belay`, as one repository with a few workspace crates, and accepted the answers under "Key Decisions". "Open decisions" lists what remains for the draft. The "Analysis" section records the review as it was found, so later decisions override its proposals.

## Analysis

Evidence marks: **checked** means read in source by a reviewer or the author's session. **Inferred** means a judgment or estimate that nothing has tested. Nothing was built or run during this review. scree released 0.5.0 while this work was in progress, so line references can move.

Paths: `scree/` and `cairn/` are the two repositories under `~/src`. `ai/` is `~/.config/home-manager/modules/home/languages/ai/`.

### Current differences (checked)

| Concern | scree | cairn |
|---|---|---|
| Environment variables that mark an agent | `CLAUDECODE`, `AI_AGENT` (`src/identity.rs:67`) | Those two plus `CLAUDE_CODE_ENTRYPOINT`, `PI_CODING_AGENT` (`src/output.rs:27-32`) |
| What those variables decide | Role, and through it output format | Output format only. Role defaults to agent |
| Role names | agent, human | agent, reviewer (stored under a database check constraint) |
| Exit 4, 5, 6 | refused, conflict, database or I/O | rejected input, wait timeout, conflict |
| Error JSON | `{"error":{code,message}}` | `{code,message}`, with code strings shared with its HTTP API |
| Bad flag | Plain text | JSON, or text when stderr is a terminal outside an agent session. `--json` is ignored |
| Empty environment variable | Ignored | Reaches the parser. An empty `--project` has a meaning |
| Author variable | `SCREE_AUTHOR` | `CAIRN_AGENT` |
| Database newer than the binary | Refused | Accepted (`src/db.rs:105-151`) |
| Git scope | Submodules unscoped. Reads `core.worktree` for separate git directories | Submodule is its own project. No `core.worktree` handling |

### Blocking problems

These are the review findings. B1 and B3 have since been decided, as noted under each.

**B1. Roles over MCP.** An explicit `--role` already overrides the agent markers (`scree/src/identity.rs:63-69`), so the CLI check on who may answer a Decision guards against mistakes and does not stop a determined caller. The current plan lets each MCP call override the role. Inferred: the model then chooses its own authority, and per-tool permission prompts cannot tell the two kinds of call apart. Both tools also fall back to the server process's `CLAUDE_CODE_SESSION_ID`, which would give every MCP caller one session and break claim ownership and comment waiting. Proposed fix: server start sets the highest role allowed and a call can only lower it. The role is not a tool parameter. Session and author arrive with each call. Cost: acting as a human over MCP then needs a second server instance or a confirmation step.

*Decision (author):* keep the per-call override and guide its use with instructions, since the command line has the same weakness. Accepted risk: a model can act as a human over MCP. The session and author fallback is a separate problem and still needs the fix above.

**B2. "Typed output plus error categories" cannot express current behavior.** A cairn wait timeout prints a normal result and exits 5, and the code says it is not an error (`src/lib.rs`, `src/error.rs:6-8`). scree prints normal output with exit 1 for a stale skill check and for an unclean sweep. cairn `get` writes raw bytes, `view` prints a bare URL, scree `graph` can print Mermaid, and scree logic writes sweep warnings to stderr. Proposed fix: an outcome type, separate from error categories, with fields for the value, status (such as timed out), warnings and optional raw content.

**B3. The proposed exit table breaks cairn consumers without an error.** `ai/skills/maintainer-review/references/cairn.md:13` retries `cairn edit` without `--base` on exit 6. Under the proposed table a real conflict moves to 5 and misses that branch, and a database failure moves to 6 and triggers an overwrite with no revision check. Consumers of scree's exit 4 and 5 need no change. Also undecided: code strings, where a busy database goes, text-mode and parse errors, and whether invalid input and a rule refusal share a number when the retry advice differs.

*Resolved:* the table under "Resolved contract" retires exit 6, so the old retry rule cannot match.

**B4. Updating all dependents does not cover databases or running processes.** cairn accepts a database newer than itself, so an old running server can keep writing after a newer CLI migrates it (inferred from per-request opening). The tools are at schema versions 7 and 3 and differ in how they apply migrations and which SQLite settings they use. Proposed fix: add the same refusal to cairn first, as a separate change. Each app keeps its own migration list and database settings. The port doesn't alter any schema.

**B5. One git scope rule would split or strand stored rows.** Both tools store project and worktree paths and match them exactly. The differences also include bare repositories, `--project` meaning and path normalization. Options: share only the detected git facts and leave the rule to each app, or count affected rows on both machines and write a data migration.

*Decision (author):* one scope rule for both tools. On the Linux workstation, a read-only check of the stored paths (3 in scree, 1 in cairn) found no submodule, bare repository or separate git directory. The Mac databases were not checked.

**B6. No place to declare per-command facts.** The concept has no place to record whether a command is exposed to MCP or limited to a role, or whether it needs a directory or writes data. Without one, each tool keeps a separate hand-written omission list (both skill generators do today) and the interfaces drift apart. notectl's MCP server omits three registered commands. Proposed fix: keep dispatch in the app, without a registry that runs commands. Require a small descriptive record per command, plus a test that the CLI, skill and MCP each include or exclude it on purpose. This conflicts with a strict reading of the "no registry" non-goal.

**B7. The pain is differing decisions, and shared code is a small part.** Estimate (inferred): 600 to 870 generic lines per tool, 2 to 5 percent of either code base, mostly written separately. So extraction is a redesign. Extracting code settles none of B1 to B5.

*Decision (author):* build the library despite the small share of generic code and the timing concern in M10.

### Other problems

| # | Problem | What the draft needs |
|---|---|---|
| M1 | `scree done` and `cairn submit` keep logic in CLI dispatch, so the MCP spike cannot reuse them "unchanged" until both are refactored. The dependency check passes on an empty core. | State the refactor as a prerequisite. Check app logic crates too, show the check failing on a deliberate violation, and compare CLI and MCP results, validation failures, role override, missing directory and error mapping. |
| M2 | scree runs git from logic, and some rules exist only in clap (`reorder` placement silently defaults to last). | List the file and subprocess effects logic may have. Give `submit` a typed source and `reorder` a placement enum. |
| M3 | A long wait has no cancellation. The CLI and HTTP versions are written separately with different limits. | Logic offers one poll, or takes a deadline and cancel signal. Adapters do the waiting. Both the timed-out and ready outcomes return a cursor. |
| M4 | A caller-supplied directory selects what is changed. scree's list and next can abandon tickets through automatic sweep. | Restrict to configured roots and declare effects. File path input and output over MCP are opt-in. |
| M5 | A context type defined wholly by each app standardizes nothing. | A library record of role, author, session, directory and database, contained in the app's context. A role and format table per app. |
| M6 | scree's skill examples pass text in double quotes, where backticks and `$` expand. scree trims text with no size limit. cairn limits size and does not trim. | Define trimming, limits, empty input, terminal stdin, one stdin reader and flag exclusivity. Add file flags and keep inline text and `-`, which existing skills use. |
| M7 | The scree and cairn skill generators differ in layout, filtering, `--check` output and prose tests. | One generator that takes prose, omissions and exit advice, with a prose test that understands heredocs and fails if it doesn't find any command. |
| M8 | A git dependency adds a release chain: library, two tools, then home-manager. Inferred risks: private repository credentials in Nix and CI, and version matching if rusqlite or clap types are exposed. The home-manager pins are already behind the manifests. | Public or private decision, pinned revision, re-exported dependencies, a build proof on both systems, library CI that builds each consumer. |
| M9 | The scree and cairn server discovery modules share a protocol but differ in threading and status contents. The Nix, launchd and CI scope is wide and uneven. | Share the transport with a generic payload, add version and process ID, and decide whether packaging belongs in a template. |
| M10 | Both tools are under three weeks old and there is no named third tool. | A decision on timing (see below). |
| M11 | "Parallel features" and success have no definition. A library gives shared plumbing, not matching domain features. | The measures below, and three real examples of missing parity. |
| M12 | scree labels every I/O error a database error. cairn hides the cause of a busy database. | Stable code plus cause chain, a diagnostic command showing resolved role and why, format, database, schema, scope and server version, and logging that never mixes into JSON. |

### Contradictions to resolve

These are inferred.

| Wanted | Conflicts with | Possible resolution |
|---|---|---|
| Tools that stay consistent | Apps own `main`, dispatch and context, so each can wire helpers differently | A black-box test suite that every tool must pass, run in its Nix checks |
| Shared code written once | Quick change while both tools are young | Define behavior in the test suite first, then move code behind it in small parts |
| No registry | The CLI, skill and MCP must each account for all commands | Descriptive records that nothing executes through |
| Callers can act in either role | Agents must not grant themselves authority | Resolve who is calling once, then decide authority and output format separately |

**Ideal result.** Adding a tool means writing its domain logic and a short description of its commands. A change to shared behavior is made once, and a failing check shows any tool that has not taken it.

### Alternative shapes

| Shape | Gains | Costs |
|---|---|---|
| Shared library | Code written once, type checking, fixes by version bump | Redesign now, releases across repositories, growing options |
| Black-box suite plus project template | Tests real binaries, no code coupling | Copied code drifts outside tested behavior |
| Written contract plus fixes in place | Cheapest, forces the decisions | Drifts without checks |
| Hybrid | The suite defines behavior, small crates provide the code, a thin template connects them | Suite, crates and template must all stay small |
| One repository for library and tools | No version skew | Releases are coupled |

The reviewers disagree. One argues for no library yet: write the contract and fix both tools, with a test suite to hold them to it (estimate: 1 to 2 days). The third tool starts from a template, and a library waits until copied code causes repeated trouble. One argues for the hybrid. The design, readiness and structure reviewers would proceed once decisions and migration are settled.

### Measures (proposed, no data behind the thresholds)

* **Consistency:** contract cases passed per tool (parse error, not found, error shape, exit codes, format per marker, role refusal, `skill --check`). Target: no undocumented difference.
* **Speed:** hours and hand-written non-domain lines to build a toy tool with one read and one write command that passes the suite and `nix flake check`.
* **Propagation:** repositories, commits, manual edits and days to ship one contract change everywhere.
* **Parity:** shared changes present in one tool and not the other after two weeks.
* **Agent results:** five fixed tasks per tool, counting usage errors, retries and mishandled exits.

### Consumers at risk

| Consumer | Depends on |
|---|---|
| `ai/pi-extensions/ralph-scree/index.ts` | `--json` fields, nonzero exits, exit 5 |
| `ai/pi-extensions/talus/index.ts`, `ai/workflows/talus/talus-claude.sh` | scree command names and JSON field paths |
| `ai/workflows/ralph-scree-loop.js` | Commands, fields, exit 5, inline `--description` |
| `ai/skills/scree-execute`, `scree-planner` | Exit 4 and 5, `--plan -` |
| `ai/skills/maintainer-review/references/cairn.md` | Exit 6, `id`, `revision` |
| Both Herdr mods | Arguments, forced roles, JSON fields, error text. May meet a binary of another version |
| `ai.nix`, `darwin.nix` | Package outputs, mod paths, data and skill directories, `services.cairn` |
| Both repositories' tests and skill prose | Codes, JSON shape, markers, exit numbers |

The search under `ai/` was targeted, so this list may be incomplete.

### Migration order if the library proceeds

1. Record binary versions, schema versions and running servers on both machines. Back up databases with SQLite's backup, not a file copy. Capture current output and exit codes.
2. Ship cairn's newer-database refusal everywhere.
3. Settle the contract. Create the library and prove Nix and cargo builds.
4. Check stored paths on the Mac against the new scope rule. Port scree with no schema change. Exit 6 becomes 8.
5. Port cairn, including exit code changes.
6. Update home-manager inputs, skills, workflows and extensions in one commit.
7. On each machine, stop loops, switch, restart manual servers, and reload mods and agent sessions.

Reverting a commit does not revert a database, which is why steps 4 and 5 change no schema.

### Tests to add to acceptance

Upgrade from each deployed schema version. Newer-database refusal. Two processes migrating at once. Output before and after for `cairn submit`, `cairn comment list --wait`, `scree done` and `scree reorder`. Consumer scripts and mods against new binaries. A role and format table. Scope cases (submodule, bare, separate git directory, linked worktree, symlinked path on macOS) against stored keys. Old CLI with new server and the reverse. Skill snapshot and `--check`. Old binaries on migrated databases. Wait cancellation.

## Resolved contract: exits and errors

The author asked for this table to be resolved. The numbers follow one safety rule: an old consumer that has not been updated must not match a number and then do something harmful.

| Exit | Code string | Meaning | What the caller does | HTTP |
|---|---|---|---|---|
| 0 | none | Success | Continue | 200 |
| 1 | `failure` | Unexpected error. Also a check that ran and found problems (stale skill, unclean sweep), which prints its normal result and no error | Read the output and report | 500 for errors |
| 2 | `usage` | The command line or request is malformed | Fix the call | 400 |
| 3 | `not_found` | The target does not exist, or no server is running for `status` | Check the id or start the server | 404 |
| 4 | `invalid` | The content was rejected (limits, bad kind, bad diagram) | Fix the input | 422 |
| 4 | `refused` | A rule forbids the action | Read the message. Do not force | 422 |
| 5 | `conflict` | Another writer got there first: claim held or stale base revision | Read current state, then decide. Never drop the guard to retry | 409 |
| 6 | retired | Never assigned | | |
| 7 | none | A wait timed out. The normal result is printed | Wait again from the returned cursor | 200 |
| 8 | `storage` | Database, schema or file system error | Report. Do not retry blindly | 500 |
| 8 | `busy` | The database stayed locked past the timeout | Retry the same command | 503 |

* Timeout is an outcome status, not an error. So is a check that found problems.
* On the command line, a JSON error is `{"error":{"code":"...","message":"..."}}` on stderr. A text error is `error: <message>` on stderr. Parse errors follow the same rule, including `--json`.
* HTTP APIs that tools own use the same code strings and statuses. cairn's HTTP API keeps its problem+json body shape.
* Apps may not add exit numbers or reuse one for a new meaning. They supply their own meaning and advice text per row for the skill.

What changes:

| Tool | Change |
|---|---|
| scree | Database and I/O errors move from exit 6 to 8. `database` becomes `storage` or `busy`. Content rejected today as refused is split into `invalid` where it applies. Exit 4 and 5 keep their meaning |
| cairn | Conflict moves from 6 to 5. Wait timeout moves from 5 to 7. `rejected_input` becomes `invalid`. `unexpected` splits into `failure`, `storage` and `busy`. CLI errors become nested |
| Consumers | Update `ai/skills/maintainer-review/references/cairn.md:13` (exit 6 retry), which should also stop dropping `--base` blindly. Update cairn's `skill/workflow.md` lines on exit 5 and 6, both skill snapshots, tests and docs |

A targeted search of the ticket skills, loop workflows and extensions found no consumer of scree's exit 6. It was not exhaustive.

## Goals vs. Non-Goals

* **In-Scope Goals:**
  * Skill generation.
  * One contract for output, errors and caller identity.
  * SQLite and git scope plumbing.
  * A test crate that checks each tool's binary against the contract.
  * Server discovery.
  * Packaging: Nix package, skill output, checks, launchd module, reusable GitHub workflows.
  * Command logic with typed input and output that does not print, exit, or read stdin, environment or working directory on its own.
  * Validation in types or logic.
  * Errors with categories that each adapter (CLI, HTTP, MCP) maps.
  * Each app defines its context type and owns `main` and dispatch.
  * No `axum` or `rmcp` dependency in the core.
  * Long markdown arrives intact through stdin or a `--<name>-file` flag.
  * MCP can be added without changing command logic. Commands are hidden from it unless opted in. Tools that depend on a directory require it as an argument.
  * Rust only, macOS and Linux, consumed from git.
  * notectl constrains the design: async, no identity, no clap or MCP types in command logic.
* **Out-of-Scope Non-Goals:**
  * A remote API beyond the tools' own web interfaces.
  * A shared operation trait or command registry.
  * graphql-document-utils.
  * Database schemas, domain logic, web pages, terminal UIs and Herdr mods.
  * MCP inside the core.

Packaging notes: launchd applies to macOS only. Whether web host and bind checks belong in the library is undecided.

## Alternatives Weighed

| Option | Technical reason |
|---|---|
| One trait whose input type serves both the command line and the wire request | Rejected in discussion with the author: process commands, local files, git context, blocking waits and clap-only rules do not fit it. |
| A shared operation trait and registry | Rejected by author's agreed scope: remote access is not needed and only notectl needs several surfaces today. Descriptive records that nothing dispatches through are allowed. |
| A remote API for scree and cairn | Rejected by author: not expected beyond their web interfaces. |
| MCP built into the core, or all commands exposed by default | Rejected by author: hidden by default. Exposure changes authority, directory handling and network reach. |
| MCP as the fix for shell escaping of markdown | Rejected in discussion with the author: quoted heredocs and file flags address it on the command line. |
| A single structured JSON input file for commands with long fields | Rejected in discussion with the author: the model would escape markdown into JSON by hand (inferred to be error-prone, not tested). |
| `@path` syntax for reading a field from a file | Rejected in discussion with the author: a comment can start with `@`. |
| MCP role fixed to agent only | Rejected by author: MCP should act in either role as the CLI can. See B1 for the accepted risk. |
| Written contract plus fixes, with no library | Rejected by author: wants the library. |
| Black-box suite plus project template, or the suite-first hybrid | Rejected by author in favor of the library. |
| An MCP call may only lower the role set at server start | Rejected by author: instructions guide the role, and the command line has the same weakness. |
| Shared git detection with separate scoping rules in each tool | Rejected by author: one rule, since neither tool is thought to be used with submodules. |
| graphql-document-utils as a first consumer | Rejected by author for now: it adds special requirements (raw documents, on-demand input, its own skill layout) for the least gain. |


## Key Decisions & Staging for Next Steps

### Decided

* Consumers are scree, cairn and future tools. Dependents can be updated together.
* The library boundary stops before schemas, domain logic, web pages, terminal UIs and Herdr mods.
* MCP is deferred and hidden by default. It supports both roles: agent by default, set at server start, with a per-call override guided by instructions.
* Build a library: one repository with a few workspace crates.
* The working name is `belay`. It may be renamed.
* The library gets no job model. A long-running command waits for its work.
* The design does not add features for tools that do not exist yet. The possible video builder is not a design input.
* Exit numbers, error codes and error shapes follow "Resolved contract".
* The library includes a test crate that runs each tool's binary against the contract.
* No MCP use is planned. The author would adopt it if it works better than the command line, so the dependency rules stay and a small MCP trial, compared against the command line on the same tasks, answers that. It does not block the library.
* Each app names its human-side role (`human` or `reviewer`). The other role is `agent`.
* One role rule on the command line: `--role`, else an agent marker means agent, else a terminal on both stdin and stdout means the human-side role, else agent. This changes cairn, which defaults to agent today. MCP defaults to agent.
* One agent marker list: `CLAUDECODE`, `AI_AGENT`, `CLAUDE_CODE_ENTRYPOINT`, `PI_CODING_AGENT`.
* One git scope rule (the choice of behavior in each case was proposed by the assistant): a submodule is its own project, a bare repository has no scope, and a separate git directory resolves through `core.worktree`.
* An empty environment variable counts as unset. `--project none` replaces cairn's empty value. The rest of each tool's `--project` meaning is unchanged.
* Each command declares a small descriptive record: MCP exposure, role, whether it needs a directory and whether it writes data. Nothing dispatches through these records, so the "no registry" non-goal stands.
* Text input is kept byte for byte except one trailing newline. This changes scree, which trims today. Long fields get file flags. `cairn submit <path>` is unchanged.
* The repository is public on GitHub and consumed by pinned tag.

### Open decisions

| # | Question | Blocks |
|---|---|---|
| 5 | Do stored paths on the Mac match the new scope rule? | Migration |
| 6 | Which missing parity between scree and cairn has hurt? | Scope of the first release, measures |

Numbers keep their original positions in this list, so resolved items are absent.

### Staging for `/egm-draft`

Order the draft as: problem, consumers and measures; scope; command contract (input, execution, outcomes, errors, output); identity and roles; adapter rules; plumbing; skill generation; packaging; compatibility and migration; crate layout and dependency rules; acceptance.

Proposed crate layout within the workspace (inferred, not agreed): `contract` (types, outcomes, identity, no input or output frameworks), `cli`, `skill`, and a plumbing crate with optional `sqlite`, `git` and `discovery` parts.
