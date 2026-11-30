# Stage 7: Critic Review

* **Target:** `docs/designs/belay-phase-1-plan.md`, lines 1-35
* **Baseline:** `docs/designs/belay-design.md`
* **Reviewers:** `egm-design`, `egm-structural` (both against `feature-spec-standard`), `egm-style`. All completed.
* **Result:** 0 Blocker, 18 Major, 9 Nit

The findings are the reviewers' claims and have not been separately verified. The design and structure reviewers received no mode and applied `REVIEW`.

## Findings raised more than once

| Topic | Finding ids |
|---|---|
| Differences from the design are incomplete or mixed with other items | D2, W4, S7 |
| Phase 0 prerequisite is missing | D1, S5 |
| Decision table lacks alternatives, deadlines or a clear question and answer | D3, S2, S3, S6, W1 |
| Publishing decision has no default | D4, W1 |
| `unsafe` environment clearing is not explained | D7, W2 |
| "Only `decision answer`" rests on one call site | D9, W3 |
| Risks, scope and non-goals are missing | D8, S1, S2 |
| Evidence paths and cells are hard to follow | D11, S4, S8, W5, W7 |
| "Condition is met" wording | D10, W8 |

## Design critic (`egm-design`)

### D1 (Major), lines 3-9: Phase 0 is never mentioned

* **Discrepancy:** The plan does not mention Phase 0, its prerequisite.
* **Rationale:** The design says work happens in phase order (design 450-456). Phase 0 requires the cairn newer-database refusal released and installed, the unsafe retry removed, backups and output captures. Line 6 pins cairn `fce138f` without saying whether it includes the refusal.
* **Recommendation:** Add a prerequisite with evidence that Phase 0 is done, or record the deviation as a decision.

### D2 (Major), lines 5, 10-18, 34: The list of differences from the design is incomplete

* **Discrepancy:** Line 229 makes an existing foreign key violation block upgrades. Neither the design's text nor its Migration table says this, although design 475 requires observed behavior differences to be listed. The crate table (design 74-83) also lists no serialization library for `belay-discovery`, whose plan API serializes and parses replies (line 239). Decision 3 names only `sha2` and `signal-hook`.
* **Rationale:** A tool could fail to open its database after a later schema step.
* **Recommendation:** Compare the whole plan with the design and add each difference. For existing violations, state whether any database has them and how a user recovers.

### D3 (Major), lines 10-18: Decisions have no alternatives or deadline

* **Discrepancy:** Each decision gives one assumption, with no alternatives, trade-offs, effect of rejection or deadline.
* **Rationale:** The standard's Alternatives Rule requires rejected options with concrete reasons. Decisions 1, 2 and 4 affect Step 1 definitions or records, yet nothing says they must be settled before the drop test. A pass could rest on assumptions later rejected. Only decision 5 is tied to a step (line 283).
* **Recommendation:** For each, list the options, the reason for the choice and the step it blocks.

### D4 (Major), lines 18, 283: Publication has no default and may expose history

* **Discrepancy:** Decision 5 has no assumption, and frames the choice only as which documents are pushed.
* **Rationale:** Step 3 pushes `main` to a public repository. If the design documents are already in its history, deleting or omitting files at the tip still publishes them. Publication cannot be reliably undone. The approved design names private home-manager paths and extensions (design 338), and this plan links to it (line 5).
* **Recommendation:** State a default (such as publishing nothing under `docs/designs/`), check the history of the branch to be pushed, and choose a clean history or explicit acceptance. Also cover links to unpublished documents.

### D5 (Major), line 14: `ByteSource` has no contract

* **Discrepancy:** The decision does not say whether the text rules (newline stripping, UTF-8, empty input, terminal refusal, one use of `-`) apply to raw bytes. Line 115 requires a limit, but gives no value for `submit` or `edit`. No facts-table row covers reading raw bytes from standard input.
* **Rationale:** A new limit would be a behavior change absent from the design's Migration table, and newline stripping would corrupt raw files.
* **Recommendation:** Define the byte rules and limit, and cite the current cairn code.

### D6 (Major), line 15: The `writes` marking rests on an unevidenced sweep

* **Discrepancy:** `list`, `graph`, `streams`, `next` and `decisions` are marked `writes` with no cited sweep and no stated consequence.
* **Rationale:** The record would no longer distinguish queries from commands that change ticket data, which a later MCP adapter reads (design 298). The facts table does not show which paths sweep, or whether others such as `tui` or `show` do.
* **Recommendation:** Cite the call sites. Compare `writes`, a separate maintenance-write field, and moving the sweep out of queries.

### D7 (Major), lines 17, 32: `unsafe` environment clearing has no safety condition

* **Discrepancy:** No safety condition, alternative or compatibility analysis is stated.
* **Rationale:** Changing the environment is sound only while no other thread can access it. Line 191 says only "first line of main", with nothing enforcing it. cairn does not clear empty variables today (line 32), so behavior changes. The affected variables are not listed. If any gives an empty value a meaning, clearing it would silently change behavior.
* **Recommendation:** List the variables and current empty-value behavior, compare a safe per-argument parser, and state the thread precondition if `unsafe` stays.

### D8 (Major), lines 20-34: No risks, limits or non-goals

* **Discrepancy:** The preamble states no risks, limits or phase non-goals.
* **Rationale:** The standard requires failure modes and mitigations. Facts 25 and 26 expose hazards (one large transaction, version read outside it) but give no effect or mitigation here. The lock appears only at line 227, and binaries that do not take that lock are not discussed. Line 8 covers only which repositories stay unchanged.
* **Recommendation:** Add a short risk table (migration race, upgrade refusal, publication, drop-test failure) and non-goals, or link to the exact design sections and add only the new risks.

### D9 (Major), line 30: Role limit is proven by one call site

* **Discrepancy:** One call to `require_human` in `answer` is offered as proof that only `decision answer` is role-limited.
* **Rationale:** It does not rule out other calls, inline role checks or agent-only rules, and cites nothing from cairn. The design's role test covers only commands recorded as limited (design 273), so a missed rule would go untested.
* **Recommendation:** Record a search of both repositories for all role comparisons and its result.

### D10 (Nit), line 34: The migration condition is declared met early

* **Discrepancy:** The condition is declared "met" from source reading.
* **Rationale:** Design 243 says Phase 1 shows support. Step 2 has not tested it, and no action is given if the test fails.
* **Recommendation:** Say "expected to be met" and name the design fallback (keep belay's own migration code).

### D11 (Nit), lines 24-32: Evidence lacks line numbers or links

* **Discrepancy:** Cells say "same", "its `src/lib.rs`" and "dependency list".
* **Rationale:** A fresh reader cannot readily verify them.
* **Recommendation:** Add line references at the pinned versions.

## Structure (`egm-structural`)

The reviewer found no defects in the heading hierarchy, table syntax or design link path. It noted that the standard is written for feature specifications while this is a phase plan under an approved design. S1 and S2 assume the standard applies and that an explicit reference to the design can satisfy it.

### S1 (Major), lines 1-10: No overview or scope section

* **Discrepancy:** The opening never says what phase 1 delivers, what it excludes, or that it has three steps with a drop gate. The done condition first appears at line 300. Lines 12 and 34 cite "step 3" and "Step 2" before any step is introduced.
* **Rationale:** The standard asks for goals and non-goals a fresh reader can follow. A short scope paragraph listing the steps, exclusions and done condition would supply this.

### S2 (Major), lines 5-35: No risks or alternatives section

* **Discrepancy:** The plan does not say that the design's "Risks and Mitigations" and "Alternatives Considered" govern it. The decision table records one assumed answer per row, including the `unsafe` startup call (row 4) and added dependencies (row 3).
* **Rationale:** The Alternatives Rule and "Risks & Limits" are mandatory. Choices beyond the approved design cannot inherit its evaluation.

### S3 (Major), lines 10-18: No decider or deadline

* **Discrepancy:** The table does not say who decides, by which step rows 1-4 must be settled, or whether work may start on the assumptions. Rows 1 and 2 appear to shape step 1 (lines 115, 76).
* **Rationale:** The reader cannot tell which items block the start of work. Add a "Decide before" column.

### S4 (Major), lines 8, 29-32: Evidence paths contradict the path convention

* **Discrepancy:** Line 8 says paths are relative to the belay repository, but `scree/src/db.rs`, `cairn/src/db.rs`, `scree/src/decision.rs`, "each `src/skill.rs`" and "each `src/main.rs`" point into other repositories.
* **Rationale:** The citations resolve to the wrong place. State a second path base at the revisions on line 6.

### S5 (Major), lines 3-8: No prerequisite entry for Phase 0

* **Discrepancy:** The plan does not say whether the design's Phase 0 is complete. Phase 0 changes and releases cairn, and line 6 pins a cairn commit without saying whether it includes that change.
* **Rationale:** The reader cannot tell whether phase 1 may start or whether the baseline is the right one.

### S6 (Nit), lines 12-18: Column contents do not match headers

* **Discrepancy:** Rows 1, 3 and 4 put statements under "Question". Row 5 puts an instruction under "This plan assumes". Row 2's answer is the bare token `writes`.
* **Rationale:** Phrase each row as a question with an assumed answer.

### S7 (Nit), lines 5, 12-18: Two kinds of item are mixed

* **Discrepancy:** The section holds items such as rows 2 and 5 that do not read as differences from the design, with no marker.
* **Rationale:** A reader may treat every row as a departure.

### S8 (Nit), lines 25-28: Evidence cells depend on row order

* **Discrepancy:** Cells use "its" and "same".
* **Rationale:** Rows break if reordered. Name the crate and file in each cell.

## Technical writing (`egm-style`)

The reviewer did not check external source claims.

### W1 (Major), lines 10-18: Table columns do not fit their contents

* **Discrepancy:** Rows 1, 3 and 4 state facts without a question. Row 5 puts an action in the assumption column and states no default, while line 283 says to push `main`.
* **Rationale:** The reader must infer what to approve. Phrase each question explicitly and give row 5 an assumption, or "No assumption; blocks step 3".

### W2 (Major), line 17: Empty-value problem is vague

* **Discrepancy:** "rejects some empty values" does not say which. The row also omits which tools are affected and what the `unsafe` call does.
* **Rationale:** The reader cannot judge the need for `unsafe`. Name the rejected flags or value types and state that the call removes empty variables from the process environment.

### W3 (Major), line 30: Claim is broader than its evidence

* **Discrepancy:** The wording covers both tools. The evidence shows one `require_human` call in a scree file.
* **Rationale:** Narrow the claim to scree, or cite a search covering both source trees and all forms of role check.

### W4 (Major), line 5: Completeness claim is not met

* **Discrepancy:** Line 68 requires exactly one of `reads`, `writes` or `local`, while the design (line 221) lists "writes data" and "local process command" as separate fields without stating exclusivity. This is not listed. Rows 2 and 5 also state no design difference.
* **Rationale:** List the restriction if it departs from the design, and describe the section as open decisions that include differences.

### W5 (Nit), lines 8, 29-32: Path convention has exceptions

* **Rationale:** State the exception for paths prefixed with a tool name.

### W6 (Nit), lines 15-16: Rows do not say why the item matters

* **Discrepancy:** Neither row says what the record controls or what `sha2` and `signal-hook` do.
* **Rationale:** Add a few words, such as hashing the skill body and re-raising the interrupt signal. For row 2, name the record choice.

### W7 (Nit), lines 25-28: Imprecise evidence cells

* **Discrepancy:** Cells rely on "its" and "same". "unless the connection says otherwise" is imprecise.
* **Rationale:** Name the file in each row and say the library uses the connection's transaction behavior (default: deferred).

### W8 (Nit), line 34: Indirect wording

* **Rationale:** Use "Source inspection shows that `rusqlite_migration` supports the foreign key check required by the design. Step 2 tests it."
