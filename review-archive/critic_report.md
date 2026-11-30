# Stage 7: Critic Review

- **Target:** `docs/designs/belay-design.md`, lines 1-391
- **Reviewers:** design (`egm-design`), structural (`egm-structural`) and style (`egm-style`), all completed, round 1
- **Standard:** feature spec standard for design and structural
- **Result:** 3 Blockers, 11 Majors and 10 Nits after merging

"Checked" marks a claim confirmed against source or by experiment after the review. Unmarked findings rest on the reviewer's reading. Bracketed IDs point to the source findings.

## Blockers

### B1. The spec has no Risks and Mitigations section

**Sources:** design-1-1, structural-1-1. **Scope:** whole spec.

The standard requires failure modes, security effects, scale limits and mitigations. Fragments sit at lines 34, 112, 161, 172, 190, 211, 227, 258 and 278. Missing topics:

- Rollback after a failed port or machine switch.
- Old skills against new binaries. An old cairn skill reads the new conflict exit 5 as "wait timed out".
- Building and tagging an unprototyped API while both tools still change.
- Tools pinning different belay tags.
- A public repository with reusable workflows consumed by movable tags, possibly with CI secrets.
- A later MCP adapter inheriting logic that reads files named by the caller.
- Contention and size limits.

**Fix:** add a table of risk, impact, mitigation and detection.

### B2. Rejected alternatives cite the author instead of a trade-off

**Sources:** design-1-2, structural-1-2, structural-1-3, style-1-11. **Scope:** lines 308-390.

- Rejections cite the author or a discussion without a link, which the standard forbids.
- "No further reason was recorded" appears on lines 372, 375, 377, 382, 384, 385, 388, 389 and 390.
- Other reasons restate the outcome or are vague: lines 312, 318, 324, 366, 373-374, 376 and 378-379.
- The main choice, a library over written fixes or a test suite, has no argument, while line 34 records the case against.

**Fix:** state the trade-off that decided each row and drop the attribution. Say what evidence would reverse the library decision.

**Assessment:** the missing link matters little for a one-author project. The missing reasons matter, and several are already in the Cons cells (line 377: a forgotten timeout exits 0).

### B3. The behavior-change table omits breaking changes

**Sources:** style-1-1 (Blocker), design-1-3 (Major). **Scope:** lines 129-147, 291-304, 606. Also raised in Stages 5 and 6.

| Missing change | Evidence |
|---|---|
| cairn busy and unexpected database errors: exit 1 to 8, HTTP busy 500 to 503 | Checked in cairn source (Stage 5) |
| cairn codes `rejected_input` to `invalid`, `unexpected` to `failure` or `storage` | Checked current codes in `cairn/src/error.rs` |
| scree code `database` to `storage` or `busy` | Checked in `scree/src/error.rs` |
| Some scree `refused` errors become `invalid` | Plan line 503 |
| scree parse errors follow the JSON or text contract | Lines 25, 147, 525 |
| scree `--role agent` on a terminal: JSON to text | Checked in `scree/docs/cli.md` |
| cairn migrations: one transaction per step to one in total | Line 228 |
| New text size limits | Line 184, plan |

**Fix:** add each row with the affected consumers.

## Major

### M1. The separate git directory rule fails on current git (design-1-4)

**Scope:** lines 233-238, 300.

The rule resolves through `core.worktree`. Checked: git 2.56.0 does not set that key for `git init --separate-git-dir`. The scree test sets it by hand. Without it, `scree/src/scope.rs` leaves linked worktrees unscoped. cairn now scopes them to their own top level, so adopting the rule would unscope them.

**Fix:** define the fallback for an unset key, state results for main and linked checkouts, and test without setting the key.

### M2. The stated setup order would break cairn's `auto_vacuum` (design-1-5)

**Scope:** lines 225-228.

Checked: `configure` in `cairn/src/db.rs` sets `auto_vacuum` on an empty database before it enables WAL. The spec lists WAL as a belay setting and says only that tool settings run "before migration". Set after WAL, `auto_vacuum` has no effect.

**Fix:** specify busy timeout, newer-version check, tool hook, WAL, then migration. The version check must precede pragma writes.

### M3. Migration has no rollback or abort criteria (design-1-6)

**Scope:** lines 280-304.

Backups are taken, but the spec does not say when to revert binaries, home-manager inputs, skills and mods, or what happens to data written after the backup. The spec also has no check for a stale skill or an old running server after the switch.

**Fix:** define rollback. Require `skill --check` and a server version check, and state whether old binaries read new rows.

### M4. Enforcement is overstated (design-1-7, style-1-2)

**Scope:** lines 38-39, 107-109, 190, 221, 248-258.

- "Types and lint rules prevent most" departures has no support. The module boundary and plain `String` text rest on review, and wrong categories rest on per-tool tests.
- Command records and logic state roles separately with no agreement check, and a later MCP adapter trusts the records.
- The lint table row omits the environment, directory and standard input bans on line 109. The planned list misses `writeln!(stdout())` and `std::env::vars`.

**Fix:** map each contract rule to its check or to "review only", test that role records agree with logic, and narrow Goal 2.

### M5. The cairn role change can record agent work as human review (design-1-8)

**Scope:** lines 155, 172, 295.

cairn now defaults to `agent`. Under the new rule, an agent with a terminal and no recognized marker becomes `reviewer`. Line 172 considers only the format effect.

**Fix:** record the risk, then require agent skills to set a role or marker, or justify terminal inference for cairn.

### M6. The choices table merges two options per row (structural-1-4, style-1-5)

**Scope:** lines 370-390.

Pros, Cons and the verdict cannot be matched to one option. Line 372 appears to reject "layered crates" although the plan has them. Line 376 ("meant to choose the trait") has no readable meaning.

**Fix:** one option per row, with the deciding property.

### M7. Migration steps and phases are numbered differently (structural-1-5)

**Scope:** lines 43, 276, 280-289, 389.

Migration steps 1-8 do not match phases 0-6. Step 6 ports cairn, while phase 6 is the MCP trial.

**Fix:** label migration steps by phase and say where phases are defined.

### M8. The one concrete cost does not follow as written (style-1-3, design-1-10)

**Scope:** line 30.

The hazard comes from renumbering, which this design introduces, so it does not show a cost of current differences.

**Fix:** state which code changes meaning, what the skill then does and what is lost.

### M9. "The library" is ambiguous (style-1-4)

**Scope:** line 227. It can mean belay or `rusqlite_migration`. Name `rusqlite_migration`.

### M10. The migration library claim has no evidence (style-1-6)

**Scope:** line 380.

"Widely used and recently updated" has no usage count, release date or check date. The row also does not weigh the missing recheck and the lock file it requires. See M7 in `zoom_out_report.md`.

### M11. Open questions do not connect to goals or steps (style-1-7, structural-1-6, design-1-10)

**Scope:** lines 57-61.

Line 60 cites a speed goal that is not among the seven goals. "Missing parity" sets the first-release scope, yet the plan fixes that scope and doesn't say when the answer is due.

## Nit

- **N1 (design-1-9, lines 155-160).** The role and session rules omit `<APP>_ROLE` and `<APP>_SESSION`. Checked: both tools support them today, so an implementer could drop them. I would raise this to Major.
- **N2 (design-1-11, lines 135-136).** Exit 1 covers failure and `Findings`. State how a caller tells them apart.
- **N3 (style-1-9, line 25).** cairn parse-error format does not depend on the terminal alone. Checked: `cairn/docs/cli.md` says it also uses the environment.
- **N4 (style-1-8, line 28).** The long-text row is a gap both tools share, under a "Difference today" column.
- **N5 (style-1-10, lines 32 and 311).** Predictions are stated as fact. Use "can" or "is likely to".
- **N6 (structural-1-6, lines 57-61).** Open Questions precedes the design it depends on. Line 61 does not point to the step that resolves it.
- **N7 (structural-1-7).** "The Problem" and "Technical Plan (Architecture)" differ from the standard's heading names.
- **N8 (structural-1-8, lines 13 and 304).** scree, cairn and notectl have no repository links, and line 304 gives a partial path.
- **N9 (style-1-12).** Unclear terms: "must not rule it out" (13), "Safe migration" (44), "movable future" for `Send` future (112), "Unanswered status" (252), "guided by instructions" (278), "thought to be used" (354).
- **N10 (style-1-13, lines 210, 220, 227).** Planned tests are described in the present tense.
