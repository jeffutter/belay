# Stage 8: Intermediate Zoom Out Review

- **Target:** `docs/designs/belay-design.md` (full file, after the Stage 7 edits)
- **Reviewer:** zoom-out (`egm-zoom-out`)
- **Result:** 5 Major and 3 Nit findings, with zero Blockers

## Major

### M1. The drop test is missing from the plan

**Scope:** lines 37, 295, 426 against 438-533

The condition for dropping the library is tested in phase 1, according to Migration and Risks. The Detailed Implementation Plan has no file, step or exit criterion for it. Phase 1 can publish and tag `v0.1.0` without the test running.

**Fix:** make the test the first phase 1 step, before the other crates and publication, and give a location for the trial code.

This is expected drift from the Stage 7 edits, which did not touch the plan.

### M2. The overwrite hazard remains until phase 5

**Scope:** lines 31, 294, 446, 622. Open from Stage 5.

The Problem gives the retry without `--base` as the concrete cost, and the fix does not depend on belay. A phase 5 rollback would also restore the unsafe text.

**Fix:** remove the advice in phase 0 using today's exit 6, then renumber it in phase 5.

### M3. cairn is asked to test refusals it does not have

**Scope:** lines 41, 593, 604, 641, 648

The plan adds `Refused` to cairn without a rule that maps to it, yet requires a real refusal test. The MCP trial also requires matching refusal and role results for cairn `submit`. Checked: the error enum in `cairn/src/error.rs` has no refusal variant.

**Fix:** require refusal and role cases only where a command has them, and add `Refused` to cairn only with a named rule.

### M4. The `done` boundary breaks the MCP pass test

**Scope:** Goals 4 and 6, lines 112, 217, 546, 641

The plan keeps the `Done` head lookup in the command-line adapter. Logic is allowed to run external programs in the `Ctx` directory, and automatic HEAD linking is part of `done`. An MCP server would have to copy the lookup, while moving it during the trial fails "logic files have no changes".

**Fix:** move the lookup into logic during the scree port.

### M5. Scope beyond the root problem

**Scope:** lines 13, 41, 420, 505-510, 529, 633-643

- Optional identity serves notectl, which is not ported, and adds a second configuration to parsing, diagnostics and tests. Remove it until notectl adopts belay, keeping identity types separable.
- Goal 6 asks whether MCP can be added without changing logic. The ten-task comparison answers whether to build MCP, and it has no threshold. Keep the pass test and drop the comparison.

**Counter-argument:** you recorded both as decisions. `concepts_brief.md` says you would adopt MCP if it worked better than the command line, which is what the comparison measures.

## Nit

- **N1 (line 302 against 539-611 and 651).** Migration requires old binaries to read new rows. The plan only checks that they open the database. Say: write with new, read with old.
- **N2 (lines 76, 203, 477).** `belay-core` may depend on serialization only, yet it re-exports derives from `belay-macros`. The example uses `belay::Specs`, and the crate table has no crate named `belay`.
- **N3 (lines 328-420).** Several rejection reasons repeat their Cons, followed by a table of more than 25 rows. Keep the rows that affect architecture. The Stage 7 rewrite caused this.

## Status of Stage 5 findings

| Stage 5 finding | Status |
|---|---|
| M1 records, `Progress`, trial | Open. `Progress` still has no consumer |
| M2 belay tagged before real use | Open. The argument pattern test helps in part |
| M3 open questions | Largely closed |
| M4 cutover and hazard | Rollback added. Hazard and lockstep switch open |
| M5 behavior table | Listed omissions covered |
| M6 `storage` and `busy` share exit 8 | Open |
| M7 migration library | Kept, with the tradeoff recorded |
| M8 review-only boundaries | Open, now acknowledged |
| Altitude (file inventory) | Open, and a source of drift such as M1 and N1 |
| N1 `doctor` | Open |
| N2 crate count | Decided |
| N3 `Report` derive | Open |
| N4 cancellation under blocking work | Open |
| N5 version skew | Partly addressed by a manual tag comparison |

Stage 5 findings were not part of the Stage 7 resolution, so "Open" means no one has accepted or rejected them yet.
