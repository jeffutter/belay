Status: resolved

# Goldfish Annotated Review Report

**Target:** `docs/designs/belay-phase-1-plan.md` (lines 1-35)

All 27 findings from `critic_report.md` are covered. Duplicates share one entry, and each id keeps its severity. The full discrepancy and rationale text is in that report.

| Suggestion | Count |
|---|---|
| PROPOSE FIX | 26 (all 18 Major, 8 Nit) |
| DECLINE | 1 Nit (D11) |
| CONTEST | 0 |
| ESCALATE | 0 |

## Choices you need to make

The edits below write in a default for each. Approving the edits approves these defaults.

1. **Publication (issue 4).** Default: publish a new history without `docs/designs/` or the root review report.
2. **Phase 0 (issue 1).** Default: step 1 may start now, and step 2 waits for Phase 0 to finish.
3. **`ByteSource` at a terminal (issue 5).** Default: refuse it, as the design does for text.

## New fact the reviewers did not raise

**E1. The plan's baseline is out of date.** This is my finding, outside the 27.

* The plan names scree 0.6.0 (`e8e35d9`) and cairn `fce138f`. The local checkouts and home-manager pins are scree v0.7.0 and cairn v0.3.0.
* scree v0.7.0 adds `export`, `import` and `src/migrations/008_uuid.sql`. Neither command is in the plan's record table.
* The design (line 457) requires step 1 to cover every command in current scree and cairn.
* Proposed edit: decision row 7 below. The record table, argument types and fixture list are outside lines 1-35. I have not edited or checked them for the new commands.

## Prioritized findings and suggestions

### Issue 1: Phase 0 is missing. D1, S5 (Major). PROPOSE FIX

* **Scope:** lines 3-8
* **Justification:** Checked, and Phase 0 is unfinished. `cairn/src/db.rs` at v0.3.0 has only `version < N` checks, so it does not refuse a newer database. The unapplied patches `cairn-refuse-newer-*.patch` are in `~/belay-baseline/`, which holds captures for `workstation` only. The maintainer-review retry has been removed.
* **Edit:** "Prerequisite" paragraph and decision row 6.

### Issue 2: Differences from the design are incomplete. D2, W4 (Major), S7 (Nit). PROPOSE FIX

* **Scope:** lines 5, 10-18
* **Justification:** The design crate table (line 82) allows `belay-discovery` only `core` and `tokio`. Plan line 68 makes `reads`, `writes` and `local` exclusive, which the design (line 221) does not. On foreign keys, the design already requires a check before commit (line 239), and cairn's version 4 step already fails on any violation. The consequence is still missing from the Migration table.
* **Edit:** widen row 3, add rows 8 and 9, and reword line 5.

### Issue 3: The decision table is unclear. D3, S3, W1 (Major), S6 (Nit). PROPOSE FIX

* **Scope:** lines 10-18
* **Justification:** Rows state facts under "Question" and don't give a deadline.
* **Edit:** new columns "Question", "Assumed answer", "Rejected option" and "Settle before".

### Issue 4: Publication has no default. D4 (Major). PROPOSE FIX

* **Scope:** lines 18, 283
* **Justification:** Checked. Commits `9c8cc39` and `bf66572` hold the design, plan, notes and `implementation_readiness_report.md`. There is no remote yet, so nothing is published.
* **Edit:** row 5, and replace line 283 with: "1. Settle decision 5, then create `jeffutter/belay` on GitHub, public, and push the history that decision allows."

### Issue 5: `ByteSource` has no contract. D5 (Major). PROPOSE FIX

* **Scope:** line 14
* **Justification:** Checked. `read_input` in `cairn/src/lib.rs` reads raw bytes up to `MAX_AUDIO_INPUT_BYTES` (100 MiB) with no trimming.
* **Edit:** row 1 and a facts row.

### Issue 6: The sweep is not evidenced. D6 (Major), W6 (Nit). PROPOSE FIX

* **Scope:** lines 15-16
* **Justification:** Checked. `sweep_auto` is called in `scree/src/lib.rs` for `tui`, `list`, `graph`, `streams`, `next`, `add`, `start`, `done` and `decisions`.
* **Edit:** rows 2 and 3 and a facts row.

### Issue 7: `unsafe` environment clearing is unexplained. D7, W2 (Major). PROPOSE FIX

* **Scope:** lines 17, 32
* **Justification:** Checked, and it matters. In `cairn/src/scope.rs`, `select` treats an empty project as "no project", and `CAIRN_PROJECT=""` reaches it. Under "empty is unset", that variable would turn detection back on. The design's Migration table lists only the `--project` flag.
* **Edit:** row 4.

### Issue 8: The role claim is too broad. D9, W3 (Major). PROPOSE FIX

* **Scope:** line 30
* **Justification:** Checked. `scree/src/ticket.rs` also refuses some agent actions on tickets marked for humans. In cairn I found no `Role::` comparison or `require_` call in command logic.
* **Edit:** replace the facts row.

### Issue 9: No scope, risks or non-goals. S1, S2, D8 (Major). PROPOSE FIX

* **Scope:** lines 1-35
* **Justification:** The design governs risks and alternatives, so the plan should link them and add only the phase's own.
* **Edit:** "Scope" and "Risks" sections.

### Issue 10: Path convention. S4 (Major), W5 (Nit). PROPOSE FIX

* **Scope:** line 8
* **Edit:** reword line 8.

### Issue 11: Evidence cells depend on row order. S8, W7 (Nit). PROPOSE FIX

* **Edit:** name the crate and file in each facts row.

### Issue 12: "Condition is met". D10, W8 (Nit). PROPOSE FIX

* **Edit:** replace line 34.

### Issue 13: Evidence lacks line numbers. D11 (Nit). DECLINE

* **Justification:** File and function names survive edits better than line numbers.

## Proposed replacement text

### Line 5

```markdown
* **Design:** [belay-design.md](belay-design.md). Departures from it and open choices are listed under "Needs a decision".
```

### Line 8, followed by a new section

```markdown
Paths are relative to the belay repository, today `~/src/human-ai-cli`. Paths that start with `scree/` or `cairn/` are in those repositories at the revisions above. scree, cairn and home-manager stay as they are in this phase.

## Scope

Phase 1 creates belay, a Rust library for the parts that scree (a ticket tracker) and cairn (a review tool) should share. Step 1, the drop test, expresses every command of both tools with belay's types and stops the project for a decision if one needs a workaround. Step 2 builds the crates and a sample tool. Step 3 publishes and tags the library. Porting the tools is out of scope. The phase is done when the conditions under "Verification" hold.

**Prerequisite:** the design's Phase 0 is unfinished. cairn v0.3.0 does not refuse a newer database, and baseline captures exist for one machine. See decision 6.

## Risks

The design's "Risks and Mitigations" and "Alternatives Considered" apply. This phase adds:

| Risk | Mitigation |
|---|---|
| The drop test fails | Stop and report the workaround before step 2 |
| `rusqlite_migration` fails the foreign key test | Keep belay's own migration code, as the design allows |
| Two processes migrate at once | Lock file and a concurrent upgrade test. No tool uses `belay-sqlite` in this phase |
| Publishing exposes private documents, which cannot be undone | Decision 5, and your go-ahead before the push |
```

### Lines 10-18

```markdown
## Needs a decision

| # | Question | Assumed answer | Rejected option | Settle before |
|---|---|---|---|---|
| 1 | How are the raw bytes of `cairn submit -` and `edit -` read, given that the lint list bans standard input in a tool? | belay-cli gains `ByteSource`: no trimming or UTF-8 check, a limit set by the tool (cairn: 100 MiB), terminal input and a second `-` refused. The terminal refusal is new behavior | A lint exception in cairn, which leaves input rules per tool | Step 1 |
| 2 | What do `list`, `graph`, `streams`, `next` and `decisions` record, given that they sweep closed worktrees? | `writes`, so a later MCP adapter does not treat them as read-only | `reads`, which hides the write. A third value, which changes the design's fields. Moving the sweep, which changes scree | Step 1 |
| 3 | May crates use dependencies outside the design's crate table? | `belay-skill` uses `sha2` for the body hash, `belay-cli` uses `signal-hook` to end by the interrupt signal, and `belay-discovery` uses `serde` and `serde_json` for replies | Writing these by hand | Step 2 |
| 4 | How are empty variables handled, given that `clap` rejects some empty values? | belay-core reads shared variables itself. An `unsafe` call, first in `main` before any thread starts, removes empty `<APP>_*` variables. `CAIRN_PROJECT=""` then detects a project where today it disables detection, so it joins the Migration table | Reading tool variables from `Env`, which loses `clap`'s help and validation | Step 1 |
| 5 | What becomes public? Design documents and a review report are in git history | Publish a new history without `docs/designs/` or the root review report, with no links to them | Push `main` as is. Rewrite `main` | Step 3 |
| 6 | May this phase start before Phase 0 is done? | Step 1 may start. Step 2 waits for Phase 0 | Wait for Phase 0 before step 1. Skip it | Step 1 |
| 7 | Which revisions does step 1 cover? | scree v0.7.0 and cairn v0.3.0. Add `export` and `import` and migration 008, and recheck the tables and facts first | Stay on the older revisions, against the design's "current" | Step 1 |
| 8 | May exactly one of `reads`, `writes` and `local` be required? The design lists writing and local as separate fields | Yes | Independent flags | Step 1 |
| 9 | Does a database with an existing foreign key violation fail to upgrade? | Yes, unchanged on disk. Add this to the Migration table and run `PRAGMA foreign_key_check` on both machines before the ports | Upgrade and keep the violation | Step 2 |
```

### Lines 24-34 (facts)

Replace rows 25-27 and 30, add two rows, and replace line 34:

```markdown
| `rusqlite_migration` runs all pending steps in one transaction, and `M::foreign_key_check()` checks before commit | `rusqlite_migration` `src/lib.rs` (`goto_up`), `src/fk_check.rs` |
| `rusqlite_migration` reads `user_version` before its transaction, which uses the connection's behavior (default: deferred) | `rusqlite_migration` `src/lib.rs` (`goto`, `to_latest`) |
| `rusqlite_migration` refuses a newer database with `DatabaseTooFarAhead` | `rusqlite_migration` `src/lib.rs` |
| `decision answer` is the only scree command limited to one role as a whole. Some ticket actions also refuse an agent. cairn's command logic has no role check | `require_human` in `scree/src/decision.rs`, role comparisons in `scree/src/ticket.rs`, search of `cairn/src` |
| scree sweeps automatically in `tui`, `list`, `graph`, `streams`, `next`, `add`, `start`, `done` and `decisions` | `sweep_auto` calls in `scree/src/lib.rs` |
| `cairn submit` and `edit` read raw bytes, up to 100 MiB from standard input | `read_input` in `cairn/src/lib.rs`, `cairn/src/limits.rs` |
```

```markdown
The source of `rusqlite_migration` indicates that it supports the foreign key check the design requires. Step 2 tests it.
```
