# Stage 5: Initial Zoom Out Review

* **Target:** `docs/designs/belay-phase-1-plan.md` (full file)
* **Baseline:** `docs/designs/belay-design.md`
* **Reviewers:** `egm-zoom-out`, `egm-inventive-catalyst` (`Mode: REVIEW`)
* **Result:** Does not pass. Zoom out found 1 Blocker, 6 Major and 3 Nit. The advisory inventive catalyst found 3 Major and 3 Nit.

Line numbers refer to the plan unless marked "design". The findings are the reviewers' claims and have not been separately verified.

## Overlap between the two reviewers

| Topic | Zoom out | Catalyst |
|---|---|---|
| Drop test compares hand-written copies with each other | Z2 | C3 |
| Two empty-variable rules, one `unsafe` | Z8 | C2 |

## Zoom out findings

**Limit stated by the reviewer:** it read only the persona, standard, plan and design, so it did not search code. Claims about reuse of scree and cairn are unverified, and project alignment was checked only against the design.

### Z1. [Blocker] Step 1 depends on types it does not create

**Scope:** lines 45, 48, 121, 141, 161, 165, 178

Step 1 creates only `lib.rs` and `spec.rs` in `belay-core`. Its `TextError` implements `Categorize` (121), which step 2 creates in `src/error.rs` (161). `global_args!` has a `values()` method (141) with no stated return type. `IdentityFlags` arrives in step 2 (165), and `Globals` (178) is never defined.

The gate that must pass before step 2 cannot be built from its own file list. Move the minimum types into step 1 and define `Globals`, or remove those dependencies from the gate.

### Z2. [Major] The drop test can pass while commands or arguments are missing

**Scope:** lines 49-50, 144-147; design 457

Criterion 1 compares records with the inventory's own `clap` tree. Both are hand-written copies. The script checks only the cases someone wrote against the current binaries. The plan has no comparison of the inventory with the real command and argument lists. A command omitted from both the inventory and the cases passes. An optional flag without a conflict or requirement doesn't need a case beyond one accepted line per command.

The project stops or continues on this result. Require a comparison of the command and argument set with the current tools, using their help output or `clap` definitions.

### Z3. [Major] The binary agreement check is unsound as described

**Scope:** lines 50, 146-147; design 25

- A rejection is recognized by `Usage:` on standard error. The design says cairn chooses JSON or text parse errors from the environment and the terminal. The script does not fix text mode or show that JSON errors contain `Usage:`. A rejection could be read as acceptance.
- The plan requires an accepted line for each command, run against the real binary. This includes `tui`, `web` and `serve`, which are long-running, and `-` cases, which read input. No timeout, input source or exclusion is given.
- A temporary database does not isolate commands such as `sweep` from the directory they run in. No working directory is stated.

### Z4. [Major] The record rules contradict the `web` record

**Scope:** lines 68, 74, 81; design 225

Line 68 says a variant with a subcommand field takes only `hidden_from_skill`. It then says a command with flags and an optional child has a record on both. `web` has a subcommand field and needs `local` (81). Read literally, the macro rejects it. State that the restriction applies only to pure groups, and how the macro tells them apart.

### Z5. [Major] The tag does not require proof of the shared parts

**Scope:** lines 263-278, 285, 300

- The sample has one read command and one write command, yet must use every crate and test a timeout (277-278). Neither command is said to wait or serve. It is unclear what produces the timeout or exercises `belay-discovery` and `run_async`. Adding commands for this changes the sample's scope.
- The plan does not say the sample's flake uses `mkTool`, or that anything calls the reusable workflows. Release and audit workflows have no stated run before `v0.1.0`.
- `mkServiceModule` is checked only by evaluating rendered fields.

State the consumer and check for each shared part, or defer parts with no consumer until the port that needs them, with a design decision.

### Z6. [Major] Publishing `main` may publish the documents the decision is meant to withhold

**Scope:** lines 18, 283

Decision 5 asks which documents are pushed, then step 3 pushes `main`. The supplied git log shows commits adding the design and this plan. If excluded documents are already in history, deleting or omitting them in a later commit does not keep them private. The plan needs a method, such as a fresh history or a rewrite before the first push, or must state that everything committed becomes public.

### Z7. [Major] Design differences are not all listed

**Scope:** lines 5, 15, 239; design 74-83

Line 5 says every difference appears under "Needs a decision". `belay-discovery` has a generic, flattened `Status<T>` with a wire reply, which needs serialization libraries. The design allows that crate only `core` and `tokio`. "Serialization" is listed for `belay-core` alone. Decision 3 covers only `sha2` and `signal-hook`. Either add the dependency to the decision or show that a re-export through core is intended.

### Z8. [Nit] Two empty-variable mechanisms, one of them `unsafe`

**Scope:** lines 17, 191, 197

belay reads shared variables itself and also exports `unsafe clear_empty_vars` for tool-specific ones. Each tool must then call it first in `main`. Consider one safe path: tool-specific variables such as `CAIRN_PORT` read through the same empty-is-unset `Env`. If `clap` integration makes that impractical, record the reason in decision 4.

### Z9. [Nit] Inventory has no stated lifetime

**Scope:** lines 49-50, 297

Full copies of both command trees live in `belay-cli` tests and stay in routine verification. Both tools are still changing (design 35). Say whether the inventory is frozen at the cited revisions, deleted after the gate or maintained. Without that, it becomes a second definition that drifts.

### Z10. [Nit] The plan relies on documents the reader does not have

**Scope:** lines 195, 302-314

"The earlier draft" and finding IDs such as B5 and M9 cannot be understood from the plan or design alone. Remove them or link their source.

## Inventive catalyst findings (advisory)

### C1. [Major] Proving the git dependency costs testing the sample against current code

**Scope:** lines 277, 283-287, 294, 300

The sample uses path dependencies in step 2, then is repointed to a pushed revision. After line 284, the sample checks exercise that older revision. Later library changes can pass them without being exercised. The plan doesn't give a way back to path testing.

**Proposed resolution (segmentation):** Run two checks: a HEAD check that overrides the git dependencies with local paths (such as a CI-only Cargo `[patch]`), and a consumer check that builds the committed git pin unmodified. Require both before the tag.

**New costs:** A second build configuration. With the override, Cargo resolves the lock file differently. The HEAD job cannot use `--locked` unchanged, and Nix may need its own override. The pin still needs periodic updates.

### C2. [Major] Keeping `clap` environment reading is treated as requiring an `unsafe` startup call

**Scope:** lines 17, 141, 181-192, 203

The plan already has an `Env` value whose `get()` treats empty as unset (line 165) and already reads shared variables outside `clap`. This leaves two rules and a safety obligation that each tool's `main` must meet.

**Proposed resolution (extraction):** Resolve tool variables such as `CAIRN_PORT` from `Env` after parsing, with the precedence flag, variable, default, then drop `clear_empty_vars`. Declare the variable name once so help, skill reference and resolution share it.

**New costs:** belay must supply the help text, value validation and error wording that `clap`'s `env` gives today. The skill reference (line 245) can no longer take variables from `clap` alone. Child processes still inherit empty variables.

### C3. [Major] Leaving current tools unchanged is paired with a weak comparison

**Scope:** lines 49-50, 143-149

The comparison is hand-written definitions, hand-written cases, and agreement on accept or reject. The tree walk (line 145) compares records only with the new definitions. An omitted flag, default or alias with no case can pass. A line accepted by both can also assign values to different arguments. The project stops or continues on this result.

**Proposed resolution (inversion):** Derive the expected commands and arguments from the current tools. Recursively compare commands, flags, defaults and possible values from their `--help` output with the inventory tree. Assert parsed values in the inventory tests for hyphen-leading, `-` and repeated cases, with expectations taken from today's source. This doesn't change either tool. State also how accepted lines for blocking commands (`web`, `serve`, `tui`) are run by the script.

**New costs:** Help-output parsing breaks when the wording changes. It also misses hidden items, conflicts and groups. Those still need cases. Value expectations are maintained by hand and go stale as the tools change.

### C4. [Nit] One `writes` flag hides the difference between maintenance and mutation

**Scope:** lines 15, 55-64, 68, 76

`list`, `graph`, `streams`, `next` and `decisions` must either hide the worktree sweep or look like deliberate mutations. The record gives `list` and `add` the same value. Decision 2 fixes only the value, not the missing distinction.

**Proposed resolution (segmentation):** Replace the boolean with an effect of `reads`, `maintains` or `writes` before v0.1.0. `maintains` still counts as writing for any read-only guarantee.

**New costs:** Every consumer must handle a third case, and the boundary between maintenance and mutation needs a written rule. It changes the design's record fields, so it belongs under "Needs a decision".

### C5. [Nit] Lint list drift is left to review

**Scope:** lines 203, 205, 267, 277; design 277

Each tool has a separate `clippy.toml`. `check-lints.sh` tests only the sample.

**Proposed resolution (preliminary action):** Have `mkTool` check that the tool's `clippy.toml` contains every entry of belay's list from the pinned revision.

**New costs:** Containment needs TOML comparison. A tag upgrade that adds an entry breaks builds until the copy is updated. Builds outside Nix are not covered.

### C6. [Nit] A database with a foreign key violation has no way forward

**Scope:** lines 221-232

Integrity is kept by leaving a database with an existing violation unable to upgrade, with no planned way to find or repair it. The integrity rule should stay.

**Proposed resolution (beforehand cushioning):** Return the offending table, row and referenced table in the error. Distinguish earlier violations from ones the migration introduced. Before the ports, run a read-only `foreign_key_check` on both machines.

**New costs:** belay needs its own check beside `rusqlite_migration`'s. That adds startup work when the database is behind, plus another error path to test. Repair stays manual.
