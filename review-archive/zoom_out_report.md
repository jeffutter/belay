# Stage 5: Initial Zoom Out Review

- **Target:** `docs/designs/belay-design.md` (full file)
- **Reviewers:** zoom-out (Z) and inventive catalyst (I)
- **Result:** 8 Major and 5 Nit findings, with zero Blockers. Findings from I are advisory.

Overlapping findings are merged. "Checked" marks a claim confirmed against source after the review. Unmarked findings rest on the reviewer's reading.

## Major

### M1. Command records, `Progress` and the MCP trial are built for consumers that do not exist (Z)

**Scope:** lines 43, 100-105, 192-211, 276-278, 438-451, 585-597

- This conflicts with the Non-Goal "Features for tools that do not exist yet".
- Skill generation needs a shown or omitted flag. Before a later MCP adapter, the plan has no reader for `mcp`, `needs_dir` or `writes`. `roles` restates a rule that command logic enforces separately.
- The cost is an annotation on every variant, plus a proc macro with its own copy of `clap` naming rules and `trybuild` tests.
- Alternative I says "MCP is not planned".
- `Progress` and `NoProgress` have no described consumer. Checked: a search of `cairn/src` for "progress" found nothing.

**Simpler option:** each tool lists the commands the skill omits. Add records, `Progress` and the trial when you decide to build an adapter.

**Counter-argument:** Goal 6 and the rejected "separate table" row show you chose records on purpose. Keeping them needs a consumer named in the document.

### M2. belay is finished and tagged before a real tool uses it (Z, I)

**Scope:** lines 394, 487, 493, 536

- The APIs of every crate are fixed from uncompiled signatures. Before the ports, the one consumer is a two-command sample, and it exists to prove packaging.
- Boundary mistakes appear during long port branches and need new tags. MCP boundary mistakes appear after both releases.
- Both tools are still changing (line 34).

**Option:** build in vertical slices. Port scree onto core, CLI and the test crate first, then cairn. Extract SQLite, git, discovery, skill and packaging after that. Tag a stable version once both tools use a slice. This also reaches Goal 1 first.

**Cost:** more tags and pin bumps. Local and shared code coexist for a while, and some files are edited twice.

### M3. The plan is fixed while the scope question is still open (Z)

**Scope:** line 59 against the Detailed Implementation Plan

"Missing parity" is said to set the scope of the first release, yet crates, APIs and file changes are already listed. Answer it before planning, or delete it. "Measuring speed" also leaves Goal 3 without a success test.

### M4. The migration is one lockstep cutover that leaves a known hazard in place and has no rollback (I, Z)

**Scope:** line 30, Migration, Phases 0 and 5

- A skill that retries a cairn edit without its revision check is a present risk to your work, as line 30 says. The fix waits until Phase 5, although it does not depend on the library.
- Both releases, one home-manager commit and stopped loops must line up. cairn exit 5 changes meaning from timeout to conflict, so old and new dependents cannot be mixed.
- No rollback is described.

**Option:** fix the instruction in Phase 0. Make dependents accept old and new error shapes, cut over one tool at a time, then remove the old branches. State that rollback is a pin revert, and test it.

**Cost:** temporary two-contract branches and a second dependent update.

### M5. The behavior-change table is missing changes (Z, I)

**Scope:** lines 291-304, 606

Verification requires every observed difference to appear in this table.

| Missing change | Evidence |
|---|---|
| cairn database busy: exit 1 to 8, HTTP 500 to 503 | Checked in `cairn/src/error.rs` and `cairn/docs/cli.md` |
| cairn storage errors: exit 1 to 8 | Checked: cairn has no storage variant, only `Unexpected` (exit 1). The plan does not say which cases become `storage` |
| cairn error code `rejected_input` to `invalid` | Checked in `cairn/src/error.rs` |
| scree splits some `refused` errors into `invalid` | Plan line 503 |
| scree parse errors become JSON | Plan line 525 only |
| cairn migrations become one transaction | Line 228 only |

### M6. `storage` and `busy` share exit 8 (I)

**Scope:** Errors and exit codes, lines 144-147

A caller can retry a locked database, while most storage errors will fail again. Text errors print `error: <message>` without the code, so a text-mode caller cannot tell them apart. One advice row also has to cover both.

**Option:** give `busy` its own number, keep 6 retired, and attach bounded retry advice.

### M7. The SQLite plan replaces working recheck code with a library that needs a lock file (Z, and I as a Nit)

**Scope:** lines 222-229, 380, 476-478

- Checked: `migrate` in `scree/src/db.rs` rereads `user_version` inside an immediate transaction before it applies pending steps. `cairn/src/db.rs` also rechecks inside each transaction.
- To cover the missing recheck, the plan adds a lock file, a lock-skip path and a two-process test on top of `rusqlite_migration`. The lock binds only processes that use it.
- The recorded reason for the library is popularity and recent updates. It does not weigh this cost.

**Option:** move scree's code into `belay-sqlite`. In either design, state that the newer-database refusal runs before the WAL pragma and `before_migrate` writes.

### M8. The command-logic and long-text boundaries rest on review (I)

**Scope:** lines 107, 190, Testing

Goals 2, 4 and 6 depend on these, and review is how the two copies diverged. The copied clippy list can drift the same way.

**Option:** add these Nix checks.

1. Reject `clap` or command-line imports in listed logic modules.
2. Walk the `clap` tree and require each free-text argument to use a belay text type or have a listed exemption.
3. Confirm each clippy config contains belay's list.

**Cost:** the import check misses re-exports. Check 2 needs an exemption list and probably a marker from the text types.

### Altitude, the eighth Major (Z)

**Scope:** lines 102-125, 177-205, 392-613

The file-by-file inventory (signatures, dependency versions, test filenames, byte limits, demo tapes) fixes as APIs what line 65 calls illustrative. It restates the contract in a second place and will go stale. Keep phases, exit criteria, component boundaries and behavior changes here. Write file lists before each phase, and make `docs/contract.md` the one contract source.

M6 and M7 are the findings I would lower to Nit if you want a shorter list.

## Nit

- **N1. Diagnostics (Z, rated Major by that reviewer, lines 264-274).** `doctor` maps to no goal or problem row, and Goal 3 omits it. The document also says its output may differ from the failed call's environment. Cut it from the first release.
- **N2. Crate count (Z, lines 67-82 and 372).** Eight crates are heavy for two consumers. The split does not stop logic from using `clap`, because each tool keeps both in one crate. Consider core, one support crate and test.
- **N3. `Report` derive (Z, lines 116-125).** Its one legal form is `#[report(done)]`, which is macro machinery for a trivial impl. A `macro_rules!` helper keeps the no-default rule.
- **N4. Cancellation (I, lines 110-111).** On a single-threaded runtime, blocking work such as the 5 second busy wait delays interrupt handling. Watch signals on another thread, or let a second interrupt force exit. Test it with the lock held.
- **N5. Version skew (I, line 69).** Tools can pin different belay tags, and nothing detects incompatible contracts. Show a contract version in `doctor` and the skill header, and check it where home-manager combines the tools. If you accept N1, use the skill header alone.
