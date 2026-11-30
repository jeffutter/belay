## What this proposes

Phase 1 builds "belay", a new Rust workspace of shared crates for command-line tools, based on code and behaviour in two existing tools, scree and cairn, which are not changed in this phase (lines 1-8). Step 1 is a go/no-go "drop test": declare every scree and cairn command with a per-command record (reads/writes/local, roles, MCP, skill visibility) and shared text-input argument types, and show current binaries parse the same cases with only listed differences (lines 36-151). Step 2 builds the core, macro, CLI, SQLite, git, discovery, skill and test crates, plus Nix and CI packaging and a sample tool (lines 153-277). Step 3 publishes the repository, proves the sample builds from a git dependency, and tags v0.1.0 (lines 279-300).

## How the existing system works, per this document

scree and cairn are separate Rust tools using `clap` and `rusqlite`, each with its own SQLite migrations (SQL files in scree, constants in cairn), its own `skill` generator that omits some commands, and shared flags read through clap from `<APP>_*` variables (lines 17, 29, 31). scree clears empty `SCREE_*` variables at startup and cairn does not; only `decision answer` is limited to the human role (lines 30, 32). Some scree commands that look read-only sweep closed worktrees and therefore write (line 15). Home-manager defines service modules `services.scree-web` and `services.cairn` (line 268). The document does not say what either tool is for.

## Findings

Reviewer: `egm-comprehension`, which read only the plan. Target: `docs/designs/belay-phase-1-plan.md` (`FeatureRange` 1-35, `DetailedRange` 36 to end). 11 Major, 6 Nit.

1. **Major. Lines 68-82, 143, 150 (records).** The record rules do not connect with the tables. Line 68 says a variant with a subcommand field takes only `hidden_from_skill`, then says "A command with flags and an optional child has a record on both" without naming such a command, the attribute keys the parent takes, or how this squares with the first sentence. The tables list `web` as `local` and `web status` as `reads` (74, 81), probably that case, but it is not stated. Line 78 marks `project relink` and `sweep` together as "writes, dir, hidden (`project` hidden as a group)", which does not say whether `sweep` is hidden individually. A reader cannot write the derive from this.

2. **Major. Line 15 against lines 74-76.** Decision 2 asks about `list`, `graph`, `streams`, `next` and `decisions`, "assumes `writes`". All are in the `writes, dir` row, but nothing marks them as provisional there, and "sweep closed worktrees" is never explained (what a sweep changes, what makes a worktree closed). The effect of answering `reads` is also unstated because the plan never says what `reads` versus `writes` controls.

3. **Major. Lines 54-64, 68-94 (record fields).** The meanings of `mcp`, `needs_dir`, `local`, `writes` and `in_skill` are never defined. `needs_dir` and `local` decide dozens of table entries; a reader cannot tell what directory is needed, or why `tui`, `web` and `skill` are "local" and not reads or writes. "MCP" is a general term, but line 94 says nothing is offered over it without saying why the field exists. The struct has both `writes` and `local` booleans while the attributes require exactly one of three, so how `reads` is encoded (both false) is only implied.

4. **Major. Lines 140-141, 161-166 (roles, identity, format).** "Role", "human name", "author", "session", `role_label`, `role_reason`, `session_explicit`, `claude_fallback`, `Scope` in `Diagnostics`, and `server`/`tool_fields` are undefined. The role rule and "the six format cases in the design's table" (169) are the test content for `belay-core`, but they exist only in the design. `resolve` and `decide` cannot be implemented or tested from this document.

5. **Major. Lines 162, 178-193, 261 (output contract).** The exit code table is the contract and is not given: only "6 retired, 7 timeout". The numbers for the eight categories, their HTTP statuses, what "retired" means, and the "meaning/advice" text are missing. `Status::Findings` and `TimedOut` have no stated exit codes. Line 261 "each marker gives JSON" uses "marker" with no definition anywhere (possibly environment variables that identify an agent), so that check cannot be written. "Parse error shape" is not specified either.

6. **Major. Lines 145-149 (pass criteria for the gate).** Step 1 can stop the project, but "workaround" is defined only as tool-written parsing or an extra argument group, and line 38 says "Stop for a decision if it fails" without saying what the decision is between. "Drop test" is never defined (dropping belay? replacing definitions?). Criterion 4 lists allowed differences, but line 120 also introduces behaviour rules (newline stripping, empty file as `usage`, terminal stdin and size limit errors). Whether these count as differences from today's tools is not said. `--lines`, `--addresses`, `reorder`, `move` are referenced as if known.

7. **Major. Lines 145-147 with 49-50 (inventory definitions).** The "inventory definitions" are `tests/inventory/scree.rs` and `cairn.rs`, copies of both command trees, but the plan does not say where "today's definition" is to be read from (repository paths of scree and cairn, which revision to build). Line 6 gives revisions but line 147 says "current `scree` and `cairn` builds". It also does not say how `check-inventory.sh` locates binaries, or how "agree" is judged for accepted cases that fail at runtime on an empty temporary database (only rejection detection by `Usage:` is given).

8. **Major. Lines 222-230 (`Database::open`).** "Behind" and "newer" compare against `user_version`, mentioned only at line 26; acceptable. But lines 25-26 note the library reads `user_version` before a deferred transaction, and step 5 only says to lock the `.migrate.lock` file; it does not say whether the version is re-read after locking, or whether the connection is set to a non-deferred transaction. Line 232's "two processes upgrade a step that cannot run twice" depends on this. `write` and `open_read_only` have no described behaviour (transaction mode, whether `setup` or version refusal apply).

9. **Major. Lines 238-239 (git, discovery).** `belay-discovery` has no statement of purpose. A reader can infer a socket that lets one process claim a database and others query a running server, but "claim", the socket location, the wire format and what `app` holds are not given; it relies on reading `cairn/src/control.rs`. In `belay-git`, "its own project" refers to a "project" concept never defined, and the `Scope` variants have no rules for when each applies (bare and separate git directory expected results are not stated, only that they are tested).

10. **Major. Lines 5, 169, 286, 310-314.** Several items point outside the document with no usable content: "design's table", "design, Open Questions", "missing parity features" (parity with what is not said, 286), and finding IDs B5-B8 and M7-M17 with no review linked or summarised. Step 3 item 4 cannot be understood, and it has no stated consequence for tagging.

11. **Major. Lines 3-33, 290-300 (purpose).** The plan never says what belay is, what scree or cairn do, or what problem the shared library solves. The design link at line 5 is the only source. A new reader learns the purpose only by guessing from crate contents.

12. **Nit. Line 14 against line 203.** "The lint list bans reading standard input in a tool" appears before the lint list and `ByteSource` are introduced. "belay-cli gains `ByteSource`" does not say what alternative the decision rejects.

13. **Nit. Line 195.** "Removes the second source in the earlier draft" refers to a draft the reader does not have.

14. **Nit. Lines 160-168, 238.** `belay-core` (and others) gives bare `src/` paths without the `crates/<name>/` prefix used in step 1; line 173 does the same for macros. Line 157 numbering "Each row is done when its tests pass" heads numbered subsections, and parts 5 and 6 list few or no file paths.

15. **Nit. Line 207-217, 243-247.** `Error` in `belay-sqlite`, and `Skill` field types (`command`, `specs`, `advice`, `slots`), are not described. `purpose.md` (277) has no stated role. "heredoc openers" and "input slot" advice content is only named.

16. **Nit. Lines 267-268.** "`test-routes`", "asset variables", "module and mod checks" and "`env-command`" (270) are tool-specific terms with no explanation.

17. **Nit. Lines 298, 300.** "The Mac" is a specific machine not introduced. Line 300 omits publishing and tagging from the done condition although step 3 includes them (step 3 item 5), so whether the tag is required is unclear.
