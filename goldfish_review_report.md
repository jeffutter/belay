Status: resolved

# Goldfish Annotated Review Report

**Target:** `docs/designs/belay-phase-1-plan.md` (lines 59-337)

All 55 findings from `implementation_readiness_report.phase1.md` are covered. The full text of each is there. Duplicates share one entry, and each id keeps its severity. The Stage 7 resolution report is saved as `goldfish_review_report.stage7.md`.

| Suggestion | Count |
|---|---|
| PROPOSE FIX, edit the plan now (part A) | 31 |
| PROPOSE FIX, record as open for a step 2 and 3 plan (part B) | 24 |
| CONTEST, ESCALATE, DECLINE | 0 |

## The choice that shapes these fixes

Step 1 is a gate that can end the project. I propose making this plan ready to run step 1 only, and writing and reviewing a step 2 and 3 plan after the gate passes. The gate result may change the shared interfaces, so declaring them now risks doing it twice.

* **Cost:** the plan is not ready for steps 2 and 3, which leaves 8 Blocker or Major ids on interfaces alone, and you review a second plan.
* **Other option:** define all of it now. That is a separate drafting pass covering the 24 findings in part B.
* The design asks for a reviewed plan before each phase (line 452). Splitting inside a phase is new, so it becomes decision 10.

## Checked by running the current binaries

* A clap value error (`scree --role boss`, `cairn list --limit 0`) prints no `Usage:` line. Every clap error tried ends with `For more information, try '--help'.`, including inside cairn's JSON error. All exit 2.
* `cairn --json --text list` exits 2 without that clap trailer. `scree --json --text list` is a clap error.
* `scree tui` without a terminal exits 2 without it.

## Part A: edit now

| Issue | Ids (severity) | Justification | Edit |
|---|---|---|---|
| Step 1 needs step 2 types | IR-B1, CD-2 (Blocker) | The file table creates only `spec.rs` | A1, A5 |
| `export` and `import` missing | IR-B2, CD-1 (Blocker) | `scree/src/cli.rs` has both | A2, A3 |
| Comparison with current binaries | IR-B3, ST-1 (Blocker), CD-3, CD-4, CD-5 (Major) | Confirmed by the runs above | A6 |
| Gate pass and fail rule | ST-2 (Blocker) | Design lines 438 and 457 include records | A6 |
| Text names and `ByteSource` | IR-B4 (Blocker), CD-11, ST-4 (Major) | `--<name>-file` flags are public | A4 |
| nextest filter | IR-M9, CD-6, ST-6 (Major) | The filter matches test names | A7 |
| `web` record rule | ST-3 (Major) | Design line 225 | A3 |
| Revisions | ST-5 (Major) | Both tools moved | A2 |
| Record wording | ST-12, CD-17 (Nit) | `get --out` writes files | A3 |
| Reserved argument ids | IR-N2 (Nit) | Shared flags would collide | A4 |
| Migration 008 | CD-7 (Major) | `scree/src/db.rs` registers `uuid_v7` | A8 |
| Lint script order | IR-M4 (Major) | The script copies the sample | A8 |
| `warn` wording and history | ST-7 (Major) | Contradicts `warn` | A8 |
| Concurrent migration result | ST-8 (Major) | No expected outcome | A8 |
| Finding id source | ST-11 (Major) | No link | A8 |
| Small step 2 gaps | IR-N1, CD-18, CD-20, ST-13, ST-15 (Nit) | One line each | A8 |

### A1. Step 1 file table

Replace the `belay-core` row and add one row:

```markdown
| `crates/belay-core/Cargo.toml`, `src/lib.rs`, `src/spec.rs`, `src/error.rs`, `src/identity.rs` | Create. Command records. `error.rs` as in step 2. `identity.rs` holds only `ToolInfo`, `Role` and `IdentityFlags`. Step 2 adds resolution |
| Dependencies in the `Cargo.toml` files | `clap` 4.6 (`derive`, `env`), `serde` 1 (`derive`), `serde_json` 1, `thiserror` 2, `syn` 2, `quote` 1, `proc-macro2` 1. Tests: `trybuild` 1 |
```

Replace `tests/inventory/main.rs`, `scree.rs`, `cairn.rs`, `cases.rs` with `tests/inventory/main.rs`, `scree.rs`, `cairn.rs`, `cases.json`.

Add after the records code block:

```rust
pub enum Role { Agent, Human }                 // belay-core identity.rs
pub struct IdentityFlags { pub role: Option<Role>, pub author: Option<String>, pub session: Option<String> }
pub struct Globals { pub db: Option<PathBuf>, pub json: bool, pub text: bool,
                     pub identity: Option<IdentityFlags> }   // belay-cli global.rs
```

### A2. Revisions

* Header: `Written against: scree v0.7.0, cairn v0.3.0, rusqlite_migration 2.9.0 source`.
* Facts: "scree migrations are plain SQL files" becomes "scree migrations are SQL files, and 008 calls the Rust function `uuid_v7`".
* Decision 7 assumed answer: "scree v0.7.0 and cairn v0.3.0, as in the tables".

### A3. Records

Rule paragraph, replacing the two sentences about subcommand variants:

```markdown
A variant whose only field is a subcommand takes no record, or `hidden_from_skill` to hide the group. A variant with its own flags and an optional subcommand, such as `web`, has a record on itself and on each child. `writes` means the command changes the database or the caller's files. In both tables `dir` is `needs_dir` and `hidden` is `hidden_from_skill`.
```

Tables: add a scree row "`export` | reads, dir". Add `import` to the "writes, dir" row. Move cairn `get` from "reads, dir" to "writes, dir".

### A4. Text types

Replace the `ByteSource` line in the code block, and add below it:

```rust
ByteSource                // positional PATH, `-` is standard input
//   resolve(self, &mut Input, limit) -> Result<Source, TextError>
pub enum Source { Stdin(Vec<u8>), Path(PathBuf) }
pub enum TextError { Terminal, SecondStdin, Empty, NotUtf8, TooLong, Io(std::io::Error) }
// Category: NotUtf8 and TooLong are `invalid`. The rest are `usage`.
```

```markdown
* The rules below on UTF-8, newlines and empty input apply to the text types only. Every text form accepts values that start with a hyphen.
* `ByteSource` returns standard input unchanged, empty included, up to `limit`. The tool reads files and directories.
* Names: `title`, `description`, `plan`, `criterion`, `option`, `handoff`, `evidence`, `rationale`, `answer`, `reason`, `question` and `body`. A file flag is `--<name>-file`.
```

In the assignments table, add each name: `abandon REASON` (`reason`), `criteria add CRITERION` (`criterion`), `comment add BODY` and `edit BODY` (`body`), `decision add QUESTION` (`question`). Add below it: "`scree export ID... | --all` and `import FILE` use plain `clap`."

"A name equal to a shared flag id (`text`, `json`)" becomes "A name equal to a shared flag id (`db`, `json`, `text`, `role`, `author`, `session`)".

### A5. Shared flags

"and a `values()` method" becomes "and `values() -> Globals`. `--role` parses to `Role`".

### A6. Pass criteria

Replace the whole section:

```markdown
### Cases

`cases.json` is a list of `{ "tool", "argv", "expect": "accept" | "reject", "differs": null | "<reason>" }`. The Rust inventory test and the script both read it.

`scripts/check-inventory.sh SCREE_BIN CAIRN_BIN` runs binaries built from the revisions above. Each case runs with a cleared environment, `SCREE_NO_SWEEP=1`, a temporary `HOME`, database and working directory outside any repository, closed standard input and a 5 second timeout. Accepted `web` and `serve` lines pass port 0, and `comment list --wait` passes `--timeout 1`. A line is rejected when the exit code is 2 and the output contains `For more information, try`. Anything else, a timeout included, is accepted. Cases with `differs` are reported and not compared.

The script also walks `--help` of each binary and of the inventory definitions, and compares command names, long flags, positionals, defaults and possible values.

### Pass criteria

1. Every command in both tables parses through the inventory definitions and has a record. A test compares record paths with the walked `clap` tree.
2. Parse cases cover, for every command, one accepted line and each conflict, requirement and group in the pinned definition, plus hyphen-leading values and `-`. The inventory test also asserts parsed values for hyphen-leading, `-` and repeated arguments.
3. The script reports no mismatch in cases without `differs`, and no help difference outside the list in criterion 4.
4. The allowed differences are: new `--<name>-file` flags, hyphen-leading values in `cairn comment add` and `scree release --handoff`, `--project none` in place of an empty value, `--json` with `--text` rejected by `clap` in cairn too, refused terminal input, empty standard input as `usage`, and error wording.
5. Each definition works without a workaround: tool-written parsing, an extra argument group that makes up for a belay type, or a record field or attribute added for one command.

If any criterion fails, stop and report before step 2. The decision may be to drop the library (design, "Risks and Mitigations").
```

### A7. Verification

The drop test commands become `cargo nextest run -p belay-cli --test inventory`, then `scripts/check-inventory.sh`.

### A8. Step 2, 3 and the end of the file

* "Each row is done when its tests pass." becomes "Each numbered part is done when its tests pass."
* Replace the `finish` bullet: "`finish` takes warnings from the result. `warn` is only for a call that is about to fail."
* Add a bullet: "`env_from_process` skips variables that are not UTF-8."
* Lint list: add `clap::Parser::{try_parse, parse_from}`, `clap::Error::exit` and `std::env::args_os`. Move the `scripts/check-lints.sh` row to part 9.
* SQLite: add "scree's `setup` registers `uuid_v7`, so the re-exported `rusqlite` enables `functions`. A test migrates with a registered function."
* SQLite tests: "two processes upgrade a step that cannot run twice" becomes "two processes upgrade at once: both succeed and the step runs once".
* `belay-git`: add "`detect(dir) -> Result<Scope, Error>`. The submodule rule removes the superproject check in `scree/src/scope.rs::detect`."
* Step 3 item 4: "Ask the author which missing parity features have caused trouble. An answer can add to the first release and does not block it."
* Under "Review findings covered": "Finding ids are defined in `implementation_readiness_report.md`, listed by phase in [belay-plan-notes.md](belay-plan-notes.md)."

## Part B: record as open

Add decision 10:

```markdown
| 10 | May steps 2 and 3 be detailed after the drop test? | Yes. This plan is ready for step 1 only. Write and review a step 2 and 3 plan after the gate passes | Define everything now | Step 1 |
```

Add this section before "Step 2":

```markdown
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
```

| Open item | Ids (severity) |
|---|---|
| Interfaces | IR-B5, IR-B7, IR-B8 (Blocker), IR-M6, CD-8, CD-9, CD-10, CD-14 (Major) |
| Sample | IR-B6 (Blocker), IR-M2, CD-15, ST-10 (Major) |
| Nix, services, workflows, dependencies | IR-M1, IR-M3, IR-M5, IR-M8, CD-12, CD-13 (Major) |
| Files and tests | IR-M7, CD-16, ST-9 (Major), CD-19, ST-14 (Nit) |
| Publishing | IR-M10 (Major) |

IR-M5 is partly met now by the step 1 dependencies in A1.
