# Stage 9: Implementation Readiness Test

- **Target:** `docs/designs/belay-design.md`, lines 438-658
- **Reviewers:** readiness (R), codebase details (C) and style (S), all completed, round 1
- **Verdict:** fails. 10 Blockers, 17 Majors and 5 Nits after merging

"Checked" means confirmed against source on 2026-11-29. "V" marks a finding I made while checking, which no isolated reviewer raised. Other findings rest on the reviewers' reading. Nothing was compiled.

## Recommendation

Many findings come from fixing file-level detail ahead of the work, against code that is still moving. Stage 5 raised this as the altitude finding. I recommend keeping phases, exit criteria, component boundaries and behavior changes in this document, then writing each phase's file list just before that phase. B1, B2, B3, B5 and B6 are design gaps that remain under either choice.

## Blockers

### B1. cairn is adding schema 4, and the setup order would delete rows (V)

**Scope:** lines 231, 236, 446, 596-598

Checked: the cairn working tree has uncommitted changes that add `SCHEMA_V4`. It rebuilds the `artifacts` table with `DROP TABLE`, and turns foreign keys off outside the transaction so child rows are not cascade-deleted.

- Phase 0 refuses `user_version` above 3, which would reject the new database.
- "Three schema constants as migrations" is stale.
- Line 231 enables foreign keys and then migrates. That line is my Stage 7 edit, and the earlier text had the same flaw. Run in that order, the rebuild would cascade-delete child rows.
- One transaction for all pending steps (line 236) leaves no place for the toggle or the foreign key check unless belay supports them.

**Fix:** migrate with foreign keys off, check them before commit, then enable them. Express the version limit as "newer than this binary", and wait for the cairn change to land before fixing counts.

### B2. The packaging plan would remove scree's Linux service (V)

**Scope:** lines 260-266, 465, 574

Checked: scree is three commits past v0.5.0. `nix/home-module.nix` now installs a systemd user service on Linux. The plan replaces it with a launchd generator that asserts macOS. `cairn/nix/home-module.nix` still asserts macOS.

**Fix:** the generator must produce both service kinds.

### B3. The drop test has no step (R, C, S, and Stage 8)

**Scope:** lines 297, 426, 444-533

Phase 1 builds a two-command sample and can tag `v0.1.0` without expressing the real commands.

**Fix:** make it the first phase 1 step, with a location, a command inventory and a pass criterion.

### B4. The text types cannot express current scree commands (R, C)

**Scope:** lines 506, 547. This is your stated condition for dropping the library.

- Checked: `decision answer TEXT` is optional and conflicts with `--accept` and `--option`. `PositionalText` requires exactly one source.
- Checked: `add TITLE` takes inline text or `-` with no file flag. No planned type does this or counts it toward the one-stdin rule.
- Checked: current text arguments set `allow_hyphen_values`, which no type requires.
- `resolve` returns a `String`, with no error or absent case.

**Fix:** add optional positional and title types, require hyphen values, and give `resolve` a result type. On this evidence the pattern gap is a design omission, with no sign yet that the library cannot support it.

### B5. The shared command-line API cannot be written (R, C)

**Scope:** lines 486, 503-508, 546, 587

- `GlobalArgs` and `IdentityArgs` need per-tool variable names and role values, and no mechanism provides them.
- `Cli<T>`, `parse`, `finish` and `run_async` lack signatures. How the caller and format reach the tool is unstated.
- The diagnostics value is also called `Report`. Its fields, how crates fill them and the `doctor` output are undefined.

### B6. Command records do not cover the real command trees (C, R)

**Scope:** lines 494, 547, 588

- Checked: cairn `Comment` is a struct variant with a field-level subcommand, which the macro rule does not accept.
- Checked: scree `Web` has its own flags and an optional child command.
- The skill omits scree's `project` group, which a subcommand variant cannot express.
- Most commands have no assigned `reads`, `writes`, `needs_dir` or visibility values.

### B7. Logic types without `clap` leave parsing undesigned (C)

**Scope:** lines 547-551, 589-592

Moving `Status`, `ForWho` and `NewStatus` breaks `--status` and `--for` value parsing, including parsing in scree web pages. Checked: cairn `Kind` and `diagram::Format` derive `clap::ValueEnum` inside logic. Choose mirror types, value parsers or another way.

### B8. "Drop `sha2`" breaks the scree build (C)

**Scope:** lines 543, 580, 586

Checked: `src/web/assets.rs`, `src/web/state.rs` and `tests/web.rs` use it, and `assets.rs` is listed as unchanged. cairn also uses it outside the skill. Keep it in both.

### B9. A required test depends on a conversation (S, R)

**Scope:** line 487. "The six format situations discussed in planning" are written nowhere. List each input and expected format.

### B10. Verification compares against captures nobody takes (S, R, C)

**Scope:** lines 444-445, 651-652

Phase 0 captures four commands and no `list` output. It also names no save location and no safe database for the commands that write.

## Major

| ID | Finding | Source | Lines |
|---|---|---|---|
| M1 | Installed versions differ from the plan baseline. Checked: home-manager pins scree v0.4.0 and cairn v0.2.1, while the plan lists scree 0.5.0. Phase 0 "install everywhere" omits the pin edit. The behavior table does not cover the 0.4.0 to 0.5.0 step. C reported v0.2.0 pins, which is wrong | C, V | 446, 621 |
| M2 | The maintainer-review fix cannot work. Checked: `cairn get` writes raw content with no revision number, so it cannot supply the new `--base`. "Compare" has no rule for a difference | C | 622 |
| M3 | Unlisted behavior changes: the comment limit moves from exit 4 to `usage` exit 2, cairn starts stripping a trailing newline from stdin, and status replies gain `version` and `pid` | R, C | 188-190, 527, 588 |
| M4 | No rule maps cairn `Unexpected` sites to `failure`, `storage` or `refused`, or says what uses `Refused`. Empty `--project` and the API code `forbidden` have no stated outcome | R, C | 593 |
| M5 | Refusal and role tests are required for cairn, which has no refusal. The MCP trial lacks compared fields, task definitions and a threshold | R, S, Stage 8 | 604, 638-643 |
| M6 | Byte-for-byte text is incomplete. Rationale and `--append` also trim, and option, evidence, abandon reason and handoff are unstated | C | 549 |
| M7 | scree has no `Ctx` file, per-command input types or logic signatures | R | 545-551 |
| M8 | The shared wait lacks a signature. Checked: the API waits under an `api` identity, and it must keep `exclude_own` off or comments by `api` stop waking it | R, C | 591, 595 |
| M9 | `finish` prints only final results. `serve` prints before blocking and bare scree prints help with exit 2, while `print!` is banned. `finish` also takes warnings twice | C | 503, 546 |
| M10 | Phase 2 has no binary or script, and no rule for deleted worktrees, which would always differ | R, C | 535-537 |
| M11 | Missing steps: role agreement tests, prose parsing in each tool, and reading new rows with old binaries | R | 565-567, 645-654 |
| M12 | Tools call workflows by tag, while the risk table requires commit hashes and limited secrets | R | 431, 575, 609 |
| M13 | `mkTool` takes no clippy arguments. Checked: scree lints with `--features test-routes`. Asset variables, extra checks and log names are also undefined | R, C | 464-465, 573 |
| M14 | Crate rules conflict: serialization-only core re-exports macros, examples use a `belay` crate that does not exist, and dependencies such as `sha2` are not allowed by the table | C, R, Stage 8 | 203, 471-477 |
| M15 | The sample consumes belay by git revision before the repository is public, with no order, URL or lock file | R | 531-533 |
| M16 | `check_binary` has no successful command to test formats with, and assertion helpers are untyped | C | 529-530 |
| M17 | Rows without concrete edits or pass conditions: "same notes", "error handling", "change only what fails", "one talus start", "each Herdr mod write", "the other documents" | S, R, C | 570-580, 624-626, 653-654 |

## Nit

- **N1.** scree `src/tui/text.rs` and `src/web/pages/mod.rs` are in neither file list, and phase 3-6 rows lack Create, Modify or Delete marks (R, C).
- **N2.** Phase 5 omits the post-switch checks and rollback from line 302 (R).
- **N3.** The trailing newline rule does not say how CRLF is handled (R).
- **N4.** Checked: cairn already has `docs/adr/0010-audio-codec.md`, so the planned `0010-adopt-belay.md` collides (V).
- **N5.** Wording at lines 461, 576, 590 and 599 is unclear (S).
