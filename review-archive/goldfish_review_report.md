# Goldfish Annotated Review Report

Status: resolved

Final choices for Issues 5-8, which replace their proposed edits where they differ: D13 uses a macro that generates the global flags. D14 as proposed. D15 allows the `clap::ValueEnum` derive in logic types. D16 as proposed.

**Target:** `docs/designs/belay-design.md` (lines 438-658, plus named spec lines)

**Summary:** of 32 findings, 21 are fixed now, 10 move to per-phase plans (still open) and 1 (M7) is split between them. None are contested. The Stage 7 report is now `goldfish_review_report.stage7.md`.

## Read this first

**The proposal:** replace the file-by-file plan with a phase-level plan, and write each phase's file list just before that phase. The old section moves to `docs/designs/belay-plan-notes.md` with the open findings, so nothing is lost.

**What it costs:** the document will still fail the implementation readiness standard, which requires exact file paths and no open design choices. That test moves to each phase plan. If you want this document to pass it, reply "patch the file lists" instead. I would then have to rewrite the tables against both repositories again.

**Why:** both tools moved during this review. scree released 0.6.0, and cairn committed schema 4 and a Linux service. Checked today with `git log`. Three statements in my Stage 9 report are already stale: the cairn change is committed, cairn also has a Linux service, and scree's version is higher.

## Choices to confirm

"Auto accept" applies all of these. I chose them. They are not recorded decisions of yours unless marked.

| # | Choice | Finding |
|---|---|---|
| D9 | Phase-level plan, file lists written per phase | all |
| D10 | Migrate with foreign keys off, check them before commit, then enable | B1 |
| D11 | One service generator for launchd and systemd | B2 |
| D12 | Text types: required and optional positional, inline-or-`-` for titles, hyphen values allowed | B4 |
| D13 | belay adds global flags to the `clap` command at run time from `ToolInfo` | B5 |
| D14 | Records accept field-level subcommands and commands with an optional child | B6 |
| D15 | Logic value types implement `FromStr` and list their values, with no `clap` derive | B7 |
| D16 | Six format cases, rebuilt from the four format rules. The original six are not written down | B9 |
| D17 | Text over the limit is `invalid` (exit 4), as cairn does today | M3 |
| D18 | `--get --out` refusals become `refused`. Taken ports stay `failure`. Empty `--project` is a usage error | M4 |
| D19 | On a cairn conflict, maintainer-review stops and reports, with no retry | M2 |
| D20 | The `Done` commit lookup moves into logic (Stage 8 M4) | M7 |
| D21 | Over the Stage 8 advice, the MCP agent-task comparison stays, as you decided earlier | M5 |

## Fixes now

Each entry: scope, problem, suggestion, edit. "Plan" means the new section under Proposed Section.

### [Issue 1] [`verification`] - Severity: Blocker (B1)
*   **Affected Scope:** [Lines 231-236](docs/designs/belay-design.md#L231-L236)
*   **Discrepancy Description:** cairn schema 4 rebuilds `artifacts` with foreign keys off. The stated order would cascade-delete child rows.
*   **Rationale:** Data loss.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Checked in `cairn/src/db.rs`. My Stage 7 edit restated the flawed order.
*   ***Proposed Edit:*** line 231 becomes: `* Opening runs in this order: set a 5 second busy timeout, refuse a database newer than the binary before any write, run the tool's setup hook (such as cairn's auto_vacuum, which must precede WAL), enable write-ahead logging, migrate with foreign keys off, check foreign keys before commit, then enable them. A test upgrades a cairn schema 3 database and keeps every child row.` Line 236 gains: `Phase 1 shows that rusqlite_migration supports this check. If it does not, belay keeps its own migration code.`

### [Issue 2] [`verification`] - Severity: Blocker (B2)
*   **Affected Scope:** [Line 262](docs/designs/belay-design.md#L262)
*   **Discrepancy Description:** A launchd-only generator removes the Linux services.
*   **Rationale:** Both tools now install a systemd user service.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Checked in both `nix/home-module.nix` files.
*   ***Proposed Edit:*** "a launchd module generator for macOS" becomes "a user service generator for launchd on macOS and systemd on Linux".

### [Issue 3] [`readiness, codebase, style`] - Severity: Blocker (B3)
*   **Affected Scope:** Phase 1
*   **Discrepancy Description:** The drop test has no step.
*   **Rationale:** belay could be tagged without it.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid.
*   ***Proposed Edit:*** Plan, phase 1 step 1.

### [Issue 4] [`readiness, codebase`] - Severity: Blocker (B4)
*   **Affected Scope:** Text input, phase 1
*   **Discrepancy Description:** Text types cannot express `decision answer` or the `add` title.
*   **Rationale:** Your drop condition.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Checked in `scree/src/cli.rs` (D12).
*   ***Proposed Edit:*** line 193 becomes: `* Positional text has a required and an optional form. A title takes an inline value or - and has no file flag. Every form accepts values that start with a hyphen, counts toward the one-standard-input rule and can be absent or fail with an error. A repeated form keeps command-line order across inline and file values.`

### [Issue 5] [`readiness, codebase`] - Severity: Blocker (B5)
*   **Affected Scope:** Caller identity, Results
*   **Discrepancy Description:** No way to give shared flags per-tool names and role values.
*   **Rationale:** The shared API cannot be written.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** The mechanism is a design choice (D13). Signatures belong to the phase 1 plan.
*   ***Proposed Edit:*** after line 102 add: `belay-cli adds the global flags to the tool's clap command at run time, using the tool's name and human-side role. Skill generation reads the same command. The diagnostics value is named Diagnostics.`

### [Issue 6] [`codebase, readiness`] - Severity: Blocker (B6)
*   **Affected Scope:** Command records
*   **Discrepancy Description:** Records do not cover cairn `Comment` or scree `Web`.
*   **Rationale:** The macro would reject real commands.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Checked in both `cli.rs` files (D14).
*   ***Proposed Edit:*** after line 214 add: `* A variant that holds a subcommand field needs no record of its own, and the macro descends into it. A command with its own flags and an optional child has a record for each. A group can be hidden from the skill.`

### [Issue 7] [`codebase`] - Severity: Blocker (B7)
*   **Affected Scope:** Command logic
*   **Discrepancy Description:** Removing `clap` from logic types leaves value parsing undesigned.
*   **Rationale:** `--status`, `--for` and `--kind` depend on it.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** D15.
*   ***Proposed Edit:*** after line 110 add: `* A value type that logic uses implements FromStr and lists its allowed values. The command-line module builds the clap parser from them.`

### [Issue 8] [`style, readiness`] - Severity: Blocker (B9)
*   **Affected Scope:** Phase 1 tests
*   **Discrepancy Description:** Six format cases exist only in a conversation.
*   **Rationale:** The test cannot be written.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** D16.
*   ***Proposed Edit:*** Plan, phase 1 format cases.

### [Issue 9] [`style, readiness, codebase`] - Severity: Blocker (B10)
*   **Affected Scope:** Phase 0, verification
*   **Discrepancy Description:** `list` is compared but never captured.
*   **Rationale:** The check cannot run.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid.
*   ***Proposed Edit:*** Plan, phase 0.

### [Issue 10] [`codebase, verification`] - Severity: Major (M1)
*   **Affected Scope:** Phase 0
*   **Discrepancy Description:** Installed versions differ from the baseline, and the pin edit is missing.
*   **Rationale:** Upgrades start from other versions.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid.
*   ***Proposed Edit:*** Plan, phase 0.

### [Issue 11] [`codebase`] - Severity: Major (M2)
*   **Affected Scope:** Phase 5
*   **Discrepancy Description:** `cairn get` cannot supply the new `--base`.
*   **Rationale:** The fix cannot work.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Stopping is safe and needs no new command (D19). Stage 5 and 8 asked for this in phase 0.
*   ***Proposed Edit:*** Plan, phase 0.

### [Issue 12] [`readiness, codebase`] - Severity: Major (M3)
*   **Affected Scope:** Behavior table, Risks, Server discovery
*   **Discrepancy Description:** Three behavior changes are unlisted.
*   **Rationale:** Verification requires them.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** D17. Keeping status output unchanged avoids the third change.
*   ***Proposed Edit:*** add table row `| Comment text from standard input loses one trailing newline | cairn |`. In the "Large text input" risk row, `usage` becomes `invalid`. In Text input, add: `Text over the limit is invalid.` In Server discovery, add: `The status commands print what they print today. Only doctor shows the version and process ID, and shows "unknown" for an older server.`

### [Issue 13] [`readiness, codebase`] - Severity: Major (M4)
*   **Affected Scope:** Errors and exit codes
*   **Discrepancy Description:** cairn `Unexpected` sites and empty `--project` have no mapping.
*   **Rationale:** Implementer choice.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** D18. `forbidden` is an HTTP-only code in `cairn/src/api.rs`.
*   ***Proposed Edit:*** after line 149 add: `In cairn, database errors become storage or busy, other file and socket errors become storage, refusals by get --out become refused (exit 1 to 4) and a taken port stays failure. An empty --project is a usage error. The HTTP-only code forbidden is unchanged.` Add table row `| Refusals by get --out move from exit 1 to 4 | cairn |`.

### [Issue 14] [`readiness, style`] - Severity: Major (M5)
*   **Affected Scope:** Phase 6
*   **Discrepancy Description:** Tests require refusals and roles that commands lack.
*   **Rationale:** Unsatisfiable.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** D21.
*   ***Proposed Edit:*** Plan, phase 6.

### [Issue 15] [`readiness, codebase`] - Severity: Major (M6, M7)
*   **Affected Scope:** Text input, phase 3
*   **Discrepancy Description:** Trimming is incomplete, and the `done` lookup sits in the adapter.
*   **Rationale:** Goal 5 and the MCP pass test.
*   ***AI Suggestion:*** PROPOSE FIX (M6 and the `done` lookup. The rest of M7 moves to the phase plan)
*   ***Justification:*** D20.
*   ***Proposed Edit:*** in Text input add: `This covers every long text field, including rationale, appended text, options, evidence, abandon reasons and handoffs. Blank checks stay.` In Command logic add: `scree done finds the commit to link inside its logic, using the directory from Ctx.`

### [Issue 16] [`readiness, codebase`] - Severity: Major (M8)
*   **Affected Scope:** Command logic
*   **Discrepancy Description:** The API wait must not exclude its own comments.
*   **Rationale:** Comments by `api` would stop waking it.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Checked in `cairn/src/api.rs`.
*   ***Proposed Edit:*** after line 115 add: `The shared wait takes a switch for ignoring the caller's own comments. The command line turns it on and the HTTP API leaves it off. The API keeps its 300 second ceiling.`

### [Issue 17] [`codebase, readiness`] - Severity: Major (M14)
*   **Affected Scope:** [Lines 76 and 203](docs/designs/belay-design.md#L76)
*   **Discrepancy Description:** The core dependency rule and the derive path are wrong.
*   **Rationale:** The crates cannot be built as written.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid.
*   ***Proposed Edit:*** line 76 dependency cell becomes `Serialization, error derives and belay-macros. No clap, axum, rmcp or tokio`. `belay::Specs` becomes `belay_core::Specs` everywhere.

### [Issue 18] [`readiness`] - Severity: Major (M12)
*   **Affected Scope:** Packaging
*   **Discrepancy Description:** Tools call workflows by tag.
*   **Rationale:** Contradicts the risk table.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Already D6.
*   ***Proposed Edit:*** in Packaging add: `Tools call the reusable workflows by commit hash.`

### [Issue 19] [`readiness`] - Severity: Nit (N2, N3, N4)
*   **Affected Scope:** Text input, plan
*   **Discrepancy Description:** CRLF handling, post-switch checks and a record number collision.
*   **Rationale:** Small gaps.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Cheap.
*   ***Proposed Edit:*** line 188 adds `A trailing newline is \n or \r\n.` The plan covers phase 5 checks and uses "the next free record number".

## Moved to phase plans (open)

| Findings | Subject | Phase |
|---|---|---|
| B8 | Keep `sha2` in both tools | 3, 4 |
| M7 (rest) | scree `Ctx`, input types, logic signatures | 3 |
| M9 | Output before blocking, help with exit 2, duplicate warnings | 1 |
| M10 | Path check program and deleted worktrees | 2 |
| M11 | Missing tests | 1, 3, 4 |
| M13 | `mkTool` clippy arguments, checks, asset variables, log names | 1 |
| M15 | Sample build order before publication | 1 |
| M16 | `check_binary` success command, helper signatures | 1 |
| M17, N1, N5 | Vague rows, file lists, wording | each |

## Proposed Section

Replaces lines 438 to the final rule. Existing text moves to `docs/designs/belay-plan-notes.md`, followed by the table above and a link to `implementation_readiness_report.md`.

```markdown
## Detailed Implementation Plan

Work happens in phase order. Before each phase, write a plan for it against the current code, with every file to create, change or delete, and review that plan for implementation readiness. [Plan notes](belay-plan-notes.md) hold an earlier file-level draft and its open review findings. The draft is input, and parts of it are wrong.

| Phase | Work | Done when |
|---|---|---|
| 0 | Remove the retry without `--base` from maintainer-review: on a conflict (exit 6 today), stop and report. Add the newer-database refusal to cairn, release it and update the home-manager pin. On each machine record versions, schema versions and running servers. Back up both databases. On a copy of each database, save output and exit codes for `submit`, `comment list --wait`, `list`, `done` and `reorder` under `~/belay-baseline/<host>/<tool>/` | The skill is rebuilt, the refusal is installed on both machines and the captures exist |
| 1 | Step 1: list every command in current scree and cairn and express each with belay text types and records. A command that needs a workaround stops the project for a decision. Step 2: build the crates and the sample. Step 3: publish after the author's go-ahead, prove the git dependency, then tag | Step 1 passes before step 2 starts. Checks pass on Linux and macOS, and the sample builds from the git dependency |
| 2 | Compare every stored path on both machines with the new scope rule, read-only. A path that no longer exists is reported and does not block | No existing path differs, or a migration is decided |
| 3 | Port scree without a schema change. Dependents change in phase 5 | Old binaries read rows written by new ones. Contract, role and prose tests pass |
| 4 | Port cairn without a schema change, from the schema current at that time. Set the maintainer-review conflict code to 5 in phase 5 | As phase 3, plus the wait tests |
| 5 | Release both tools. Change home-manager in one commit, then switch each machine as under Migration | `skill --check` passes, server versions match and each consumer run meets its expected result, written in the phase plan |
| 6 | MCP trial on unmerged branches: scree `done` and cairn `submit` | Logic files are unchanged. Success, validation failure and missing directory match for both in value, error code and status. Refusal and role override match for `done`. The five tasks per tool are written down before they run |

Phase 1 format cases:

| Flags and environment | Streams | Format |
|---|---|---|
| `--json` | terminal | JSON |
| `<APP>_FORMAT=text`, agent marker | terminal | text |
| agent marker | terminal | JSON |
| `--role` human side, agent marker | terminal | JSON |
| `--role agent`, no marker | terminal | text |
| no marker | piped input, terminal output | text |

Every phase runs `nix flake check`, `cargo nextest run` and clippy with the shared list. For each listed call, add it once on purpose and see clippy fail. `scripts/check-core-deps.sh --self-test` guards the dependency rule. Each observed behavior difference must appear in the Migration table. New decision records take the next free number.
```
