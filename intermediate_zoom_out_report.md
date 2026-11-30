# Stage 8: Intermediate Zoom Out Review

* **Target:** `docs/designs/belay-phase-1-plan.md` (full file, after the Stage 7 fixes)
* **Baseline:** `docs/designs/belay-design.md`, plus `zoom_out_report.md` from Stage 5
* **Reviewer:** `egm-zoom-out`
* **Result:** Does not pass (1 Blocker, 6 Major, 2 Nit)

The reviewer did not search code, so facts and reuse claims are unverified. Plan line numbers apply unless marked "design". Z ids are the Stage 5 zoom-out findings and C ids are the Stage 5 catalyst findings.

## Findings

### N1. [Blocker] The step 1 gate still cannot be built (Z1)

**Scope:** lines 69, 144, 184, 188, 201

`TextError` implements `Categorize`, which step 2 creates. `global_args!` exposes `values()` without a return type, `IdentityFlags` arrives in step 2 and `Globals` is undefined. Move the minimum types into step 1 or drop the dependencies.

### N2. [Major] The step 1 revision and prerequisite are unsettled in the body

**Scope:** lines 6, 12, 14, 36, 37, 61-160, 323

The decision table assumes scree v0.7.0 and cairn v0.3.0. The header, record tables, argument assignments and facts still describe scree 0.6.0 and cairn `fce138f`. Decision 7 adds `export`, `import` and migration 008, which have no records, types or fixtures. Design line 457 requires "current".

Line 14 says cairn v0.3.0 lacks the newer-database refusal. The plan does not say which release adds it. Decision 6 holds step 2 until Phase 0 is done, but line 323 and Verification omit that condition, and no step checks it. Update the tables before review, or defer approval.

### N3. [Major] Decision 4 adds scope, `unsafe` and an unlisted departure (Z8, C2)

**Scope:** lines 34, 55, 215, 221, 304-310

The design (line 165) has core receive facts from an adapter. "belay-core reads the shared variables" may conflict with that, and with `Env` being passed in (line 188). The question is about `clap` rejecting empty values, yet the answer changes cairn project detection. It adds a Migration row that no step writes. Say who edits the design, or read tool variables without `unsafe`.

### N4. [Major] "Departures are listed" is still untrue

**Scope:** lines 5, 33, 180-200, 262; design 74-85, 314-336

Decision 3 now covers `serde` and `serde_json`. The new terminal refusal in `ByteSource` (decision 1) changes cairn behavior and has no Migration row, unlike decisions 4 and 9. Decision 8 changes the record model. Add the missing entry.

### N5. [Major] The publication method is not usable

**Scope:** lines 25, 35, 306-307

Decision 5 excludes `docs/designs/` and "the root review report", singular. The worktree has more root files: the stage reports, `concepts_brief.md`, `design_draft.md` and `review-archive/`. List what is allowed instead.

A new history also leaves local `main` diverged from the public repository. The plan does not say which branch becomes canonical, or where the design lives afterwards, although later phases need it (design 452). `docs/adr/0001` and `docs/contract.md` must also meet the "no links" rule.

### N6. [Major] The gate comparison is unchanged (Z2, Z3, C3)

**Scope:** lines 72-73, 168-174

Hand-written trees are compared with hand-written cases. No check derives the command and flag set from the current tools. Detection of rejection by `Usage:` does not fix text mode. The `tui`, `web`, `serve` and standard input cases have no timeout, input or working directory.

### N7. [Major] The new risk table overstates mitigation

**Scope:** lines 18-25, 57; design 37, 438, 443-448

* Line 24 offers a lock file and test, then says no tool uses `belay-sqlite` in this phase. That defers the exposure.
* Line 18 imports all design risks, including port and switch risks outside this phase.
* Line 22 stops for a decision (line 61) without saying that the design's default is to drop the library.
* Lines 23 and 57 repeat the fact at line 46.

Cut the table to risks specific to this phase.

### N8. [Nit] Decision 9 adds work without a step (C6)

**Scope:** lines 39, 252, 255

The `foreign_key_check` run on both machines and the Migration row have no owner. Assign them to a phase.

### N9. [Nit] Scope and facts repeat later text

**Scope:** lines 12, 55, 57, 323

Scope restates the steps and gate. The fact at line 55 matters only to decision 4. "The conditions under Verification hold" (line 12) differs from line 323, which adds two conditions outside the table.

## Status of Stage 5 findings

| Id | Status |
|---|---|
| Z1 | Open (N1) |
| Z2, Z3 | Open (N6) |
| Z4 | Open. Line 91 still conflicts with the `web` record (line 104) |
| Z5 | Open. The sample (line 300) lacks a timeout source, discovery use, `mkTool` use and a workflow run |
| Z6 | Addressed in principle by decision 5 and line 306. Gaps in N5 |
| Z7 | Partly closed (see N4) |
| Z8 | Open (N3) |
| Z9 | Open. The inventory has no stated lifetime |
| Z10 | Open. "Earlier draft" (line 218) and finding ids (lines 325-337) |
| C1 | Open. No check of the sample against current library code after line 307 |
| C2 | Open (N3) |
| C3 | Open (N6) |
| C4 | Open as a design choice. Decision 2 records the rejected third value |
| C5 | Open. `check-lints.sh` covers only the sample (line 228) |
| C6 | Partly addressed by decision 9. Error detail and a repair path are absent |
