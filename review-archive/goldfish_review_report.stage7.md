# Goldfish Annotated Review Report

Status: resolved

**Target:** `docs/designs/belay-design.md` (lines 1-391)

**Summary:** 22 PROPOSE FIX, 2 DECLINE, 0 CONTEST, 0 ESCALATE. Severities are the merged ones in `critic_report.md`.

## Decisions to confirm before you accept

"Auto accept" applies every proposal, including these choices. The reviewers found the gaps. I chose the answers below.

| # | Choice proposed here | Finding |
|---|---|---|
| D1 | Rewrite the reasons for rejected alternatives from their Cons cells. For the rows that said no reason was recorded, these are my reconstructions | Issue 2 |
| D2 | A linked worktree of a separate git directory without `core.worktree` has no scope (scree's behavior today) | Issue 4 |
| D3 | Rollback reverts the home-manager commit. Any failed phase 5 check triggers it | Issue 6 |
| D4 | Every role-limited command gets a test that calls it with the other role | Issue 7 |
| D5 | An agent harness without a recognized marker must set `<APP>_ROLE=agent` | Issue 8 |
| D6 | Reusable workflows are pinned by commit hash | Issue 1 |
| D7 | The missing parity answer can add to the first release but does not block phase 1 | Issue 14 |
| D8 | Test your drop condition in phase 1, before belay is tagged, against every scree and cairn command | Issues 1, 2 and 10 |

**Your answers (applied to Issue 2):** the library exists to keep behavior in sync and interface patterns consistent. You would drop it if it could not support the argument patterns the tools need.

Edits stay within lines 1-391. Plan rows that need matching changes are listed at the end for Stage 9.

## Prioritized Findings & AI Suggestions

### [Issue 1] [`egm-design`, `egm-structural`] - Severity: Blocker
*   **Affected Scope:** [Lines 1-391](docs/designs/belay-design.md#L1-L391) (whole spec)
*   **Discrepancy Description:** No Risks and Mitigations section.
*   **Rationale:** The standard requires failure modes, security effects, scale limits and mitigations.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid. The risks are scattered and several have no mitigation.
*   ***Proposed Edit:***
    *   Location: after "Choices within the plan", before the rule above the Detailed Implementation Plan
    *   Change: insert this section.

```markdown
## Risks and Mitigations

| Risk | Effect | Mitigation | How it shows |
|---|---|---|---|
| The library cannot express an argument pattern a tool needs | The library is dropped | In phase 1, express every scree and cairn command with the belay argument types and command records before tagging | A command that needs a workaround |
| A port or machine switch fails | A tool or its dependents stop working | Rollback in Migration. No schema change | Phase 5 verification |
| An old skill runs against a new binary | The old cairn text reads conflict (5) as a wait timeout | Skills and binaries change in one commit. Agent sessions are reloaded | `skill --check` after the switch |
| The belay API is wrong because nothing was prototyped and both tools still change | Rework and new tags during the ports | The sample tool in phase 1. File lists are checked again before each port | Port branches need belay changes |
| Tools pin different belay tags | The contract differs between tools | Both tools move to a new contract tag in the same home-manager commit | Compare the pinned tags |
| A public repository supplies workflows that run with repository secrets | A changed tag runs other code in a tool's CI | Pin reusable workflows by commit hash and pass only the secrets each needs | Review of pin changes |
| A later MCP adapter runs logic that reads files named by the caller | A caller reaches files outside its project | Commands are hidden from MCP unless opted in. File inputs need their own review before opt-in | Adapter review |
| A caller takes the human-side role | Agent work is recorded as human work, or a human-only command runs | Roles are not a security boundary. See Caller identity | Role and reason in `doctor` |
| Another local user or process reaches the discovery socket | It reads server status or poses as a server | The socket sits beside the database and relies on file permissions. Replies have size limits and a 2 second timeout | Discovery tests |
| Many writers contend for one database | Commands fail after the 5 second timeout | Short write transactions and the `busy` code | `busy` errors |
| Large text input | Memory use or oversized rows | Each text field has a limit set by the tool | `usage` error |
```

### [Issue 2] [`egm-design`, `egm-structural`, `egm-style`] - Severity: Blocker
*   **Affected Scope:** [Lines 306-390](docs/designs/belay-design.md#L306-L390) (Alternatives Considered)
*   **Discrepancy Description:** Rejections cite the author instead of a trade-off. Nine rows record no reason.
*   **Rationale:** The standard forbids unlinked attribution and requires concrete technical or scope reasons.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** The decisions came from a planning discussion with no issue to link, so the attribution adds nothing a reader can check. The reasons below restate recorded Cons or recorded discussion reasons (D1). The reasons for A and B and the drop condition come from your answers (D8 sets when it is tested).
*   ***Proposed Edit:***
    *   Location: each "Reason for Rejection" line, A to J
    *   Change:

| Alternative | New reason |
|---|---|
| A | Separate fixes leave two copies to keep in sync by hand. A library keeps behavior in sync and interface patterns consistent. |
| B | A suite or template leaves copied code in each tool, which can drift outside the tested behavior. A library keeps behavior and interface patterns in one place. The hybrid also adds a template to maintain. |
| C | Coupled releases. Each tool upgrades from a pinned tag on its own schedule. |
| D | Process commands, local files, git context, blocking waits and `clap` rules do not fit one input type, and only notectl needs several interfaces. Records that nothing executes through cover the shared facts. |
| E | It adds authentication and another interface, and no caller needs one beyond the web interfaces. |
| F | It widens what a caller may do, depends on the server's directory and adds a network write path. |
| G | Acting as a human would need no MCP or a second server. The command line has the same weakness, so the risk is accepted. |
| H | Tools would keep differing on submodules and separate git directories. The stored paths on Linux are unaffected, and phase 2 checks both machines. |
| I | Standard input and file flags cover the need. MCP is not planned, JSON needs Markdown escaped by hand (inferred to be error-prone, not tested) and a comment can start with `@`. |
| J | It needs raw documents, input loaded on demand and its own skill layout, which no first-release tool needs. |

    *   Location: after line 34, append: `The author would drop the library if it could not support the argument patterns the tools need. Phase 1 tests this.`
    *   The choices table is replaced under Issue 9.

### [Issue 3] [`egm-style`, `egm-design`] - Severity: Blocker
*   **Affected Scope:** [Lines 291-304](docs/designs/belay-design.md#L291-L304) (Migration table)
*   **Discrepancy Description:** The behavior-change table omits breaking changes.
*   **Rationale:** Verification requires every difference to appear in it.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid. `concepts_brief.md` ("Resolved contract") already listed several of these changes, and the draft dropped them.
*   ***Proposed Edit:***
    *   Location: end of the table
    *   Change: add these rows, and add "cairn's `skill/workflow.md` and HTTP API clients" to the dependent files sentence.

```markdown
| Database busy moves from exit 1 to 8, and HTTP 500 to 503 | cairn |
| `unexpected` splits into `failure`, `storage` and `busy`, and storage errors move from exit 1 to 8 | cairn |
| `rejected_input` becomes `invalid` | cairn |
| `database` becomes `storage` or `busy` | scree |
| Rejected content moves from `refused` to `invalid`, still exit 4 | scree |
| Parse errors follow the JSON or text error contract | scree |
| `--role agent` on a terminal prints text instead of JSON | scree |
| Pending migrations apply in one transaction instead of one per step | cairn |
| Long text fields gain a size limit | scree |
```

### [Issue 4] [`egm-design`] - Severity: Major
*   **Affected Scope:** [Lines 231-239](docs/designs/belay-design.md#L231-L239) (Git scope)
*   **Discrepancy Description:** The separate git directory rule needs `core.worktree`, which current git does not set.
*   **Rationale:** Linked worktrees could lose their scope.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Confirmed with git 2.56.0. `git worktree list` from a linked worktree also reports the git directory, not the main checkout, so the root cannot be recovered that way (D2).
*   ***Proposed Edit:***
    *   Location: line 237
    *   Change:

```markdown
* With a separate git directory, the main checkout is a root checkout. A linked worktree finds that root through `core.worktree`. Current git does not set the key, and without it the linked worktree has no scope. Tests cover both cases.
```

    *   Replace the Migration table row for line 300 with: `| Linked worktrees of a separate git directory have no scope unless core.worktree is set, and detected paths are canonicalized | cairn |`

### [Issue 5] [`egm-design`] - Severity: Major
*   **Affected Scope:** [Lines 225-228](docs/designs/belay-design.md#L225-L228) (SQLite)
*   **Discrepancy Description:** The setup order would break cairn's `auto_vacuum`.
*   **Rationale:** It takes effect only before WAL on an empty database.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Confirmed in `configure` in `cairn/src/db.rs`.
*   ***Proposed Edit:***
    *   Location: line 225
    *   Change:

```markdown
* Opening runs in this order: set a 5 second busy timeout, refuse a newer database before any write, run the tool's setup hook (such as cairn's `auto_vacuum`, which must precede WAL), enable write-ahead logging and foreign keys, then migrate.
```

### [Issue 6] [`egm-design`] - Severity: Major
*   **Affected Scope:** [Lines 280-289](docs/designs/belay-design.md#L280-L289) (Migration)
*   **Discrepancy Description:** No rollback or abort criteria.
*   **Rationale:** The switch is manual and per machine, with no check for stale skills or old servers.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid (D3). The ports change no schema, which is what makes a binary rollback possible.
*   ***Proposed Edit:***
    *   Location: after the migration list
    *   Change:

```markdown
After each switch, run `skill --check` and compare each running server's version with the installed binary. If a check or a consumer run fails, stop and revert the home-manager commit, rebuild, restart servers and reload sessions. The databases stay in place, since no schema changes. Phase 3 and 4 verification must show that the old binaries read rows written by the new ones. Restore a backup only for damaged data, because it discards later writes.
```

### [Issue 7] [`egm-design`, `egm-style`] - Severity: Major
*   **Affected Scope:** [Lines 38-39](docs/designs/belay-design.md#L39) and [248-258](docs/designs/belay-design.md#L248-L258)
*   **Discrepancy Description:** Enforcement is overstated.
*   **Rationale:** "Most" is unmeasured, several rules rest on review, and role records can disagree with logic.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid (D4).
*   ***Proposed Edit:***
    *   Location: Goal 2, first two sentences
    *   Change: `2. **Checked behavior.** Types, lint rules and tests catch the departures listed under Testing. The rest are left to review and are listed there.`
    *   Location: Testing table, lint row
    *   Change: `| Clippy disallowed-methods and disallowed-macros in each tool | Listed calls that exit, parse, print, or read the environment, working directory or standard input |`
    *   Location: Testing table, new row: `| A tool test that calls each role-limited command with the other role | A role record that disagrees with the logic |`
    *   Location: after line 258, add: `Review alone covers the import boundary between logic and clap, long text declared as a plain String, a copy of the lint list that has drifted and calls the list does not name.`

### [Issue 8] [`egm-design`] - Severity: Major
*   **Affected Scope:** [Lines 153-161](docs/designs/belay-design.md#L153-L161) (Caller identity)
*   **Discrepancy Description:** An agent with a terminal and no marker becomes `reviewer` in cairn.
*   **Rationale:** Agent work would look like human review.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid. cairn defaults to `agent` today, and its skill files set no role (D5).
*   ***Proposed Edit:***
    *   Location: after line 161
    *   Change: `* Accepted risk: an agent that has a terminal and sets no listed marker is recorded in the human-side role. This is new for cairn. A harness without a marker must set <APP>_ROLE=agent.`

### [Issue 9] [`egm-structural`, `egm-style`] - Severity: Major
*   **Affected Scope:** [Lines 368-390](docs/designs/belay-design.md#L368-L390) (Choices within the plan)
*   **Discrepancy Description:** Rows merge two options, and the chosen option is often unnamed.
*   **Rationale:** Pros, Cons and verdict cannot be matched.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid. "Fewer crates" reflects the layout proposed in `concepts_brief.md`. Reasons follow D1.
*   ***Proposed Edit:***
    *   Location: the whole table
    *   Change:

```markdown
| Rejected option | Chosen instead | Gain given up | Deciding drawback |
|---|---|---|---|
| Fewer crates, with one supporting crate and optional features | One crate per concern | Fewer manifests | A catch-all crate whose merged features let logic use `clap` unnoticed |
| Command records in a separate table | Derive macro | Plain data, no macro | A renamed or forgotten command is found only by a test |
| Command records attached to `clap` | Derive macro | Names written once | Needs an unstable `clap` feature, and a forgotten record is found only by a test |
| Result wrapper type | `Report` trait | Status visible in the signature | Every result is wrapped, and fields collect on one type |
| Result side channel | `Report` trait | Could also carry progress | Status is absent from signatures and can be ignored |
| Result trait with defaults | No defaults | Less code for simple results | A forgotten timeout status compiles and exits 0 |
| Full Rust test harness | Binary checks and helpers | Forces a case for each contract row | Causing real conflicts and timeouts through it is awkward |
| Case files | Binary checks and helpers | Shows a case for each contract row | Causing real conflicts and timeouts through them is awkward |
| Hidden test commands in the binary | Binary checks and helpers | No per-tool setup | Tests belay's code and a different build, not real commands |
| belay's own migration code | `rusqlite_migration` | scree's code already rechecks the version under the lock | belay would maintain it. The chosen library instead costs an added lock file |
| Discovery server on threads | `tokio` task | No `tokio` dependency | cairn changes, and `tokio` is already accepted |
| Both discovery server kinds | `tokio` task | A choice per tool | Two versions to keep alike |
| A single-check loop | Opt-in async | Logic stays synchronous | Poor fit for long work |
| Blocking logic with a cancel signal | Opt-in async | Logic stays synchronous | A forgotten signal check prevents cancellation |
| Every command async | Opt-in async | One kind of command | Large changes to scree, and hidden blocking calls |
| Two declared text fields | `TextArg` type | Plain `clap` | A forgotten file flag compiles |
| An attribute macro for text fields | `TextArg` type | The least code in each tool | Rewritten types give confusing errors |
| Role-based output format | Marker-based format | Role and format agree | An agent passing the human role gets text, and a person piping input gets JSON |
| `CAIRN_AGENT` alias | One `<APP>_AUTHOR` name | Existing settings keep working | Alias rules to carry, while dependents can be updated together |
| A variable name per tool | One `<APP>_AUTHOR` name | No rename | Names differ by tool |
| Separate logic crate | Module boundary | The build enforces the boundary | More restructuring now. The boundary can change later |
| Optional `clap` feature | Module boundary | CI enforces the boundary | Mistakes show only in CI |
| Debug flag | Diagnostic command | Reports the failing call | Needs a rerun of writes |
| No diagnostics | Diagnostic command | Costs nothing | Problems are found by reading code |
| MCP check on the sample tool in phase 1 | Trial after the ports | Finds a bad boundary early | Throwaway work on a sample that is simpler than real commands |
| No MCP trial | Trial after the ports | Costs nothing | The MCP goal stays unproven |
| Identity required in every tool | Optional identity | One configuration to build and test | A tool such as notectl would carry unused roles |
```

### [Issue 10] [`egm-structural`] - Severity: Major
*   **Affected Scope:** [Lines 280-289](docs/designs/belay-design.md#L280-L289) (Migration)
*   **Discrepancy Description:** Steps 1-8 do not match phases 0-6, which are cited before definition.
*   **Rationale:** "Phase 6" resolves to the wrong step.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid.
*   ***Proposed Edit:***
    *   Location: the numbered list
    *   Change:

```markdown
The Detailed Implementation Plan uses these phase numbers.

* **Phase 0:** Record installed versions, schema versions and running servers on both machines. Back up databases with SQLite's backup. Capture current output and exit codes. Add the newer-database refusal to cairn and install it everywhere.
* **Phase 1:** Create belay. Express every scree and cairn command with its argument types and command records, and drop the library if they cannot be supported. Pass the packaging proof.
* **Phase 2:** Check stored paths on both machines against the scope rule.
* **Phase 3:** Port scree, without a schema change.
* **Phase 4:** Port cairn, without a schema change.
* **Phase 5:** Update home-manager inputs, skills, workflows and extensions together. On each machine, stop ticket loops, switch, restart manual servers, and reload Herdr mods and agent sessions.
* **Phase 6:** Run the MCP trial.
```

### [Issue 11] [`egm-style`, `egm-design`] - Severity: Major
*   **Affected Scope:** [Line 30](docs/designs/belay-design.md#L30) (The Problem)
*   **Discrepancy Description:** The one concrete cost does not follow as written.
*   **Rationale:** It does not say which code changes meaning or what is lost.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Checked the installed source file. It retries without `--base` on exit 6, which is cairn's conflict code today, so it can overwrite a newer revision now.
*   ***Proposed Edit:***
    *   Location: line 30
    *   Change: `These differences have a cost, and one instruction shows how exit numbers get misused. The maintainer-review skill tells an agent that gets exit 6 from cairn edit to run it again without --base, the revision check. Exit 6 is cairn's conflict code, so the retry overwrites the revision another writer published. Reusing 6 for a new error would trigger the same retry.`
    *   Separate from this document: that skill file can be fixed today in `~/.config/home-manager`. I will not edit it unless you ask.

### [Issue 12] [`egm-style`] - Severity: Major
*   **Affected Scope:** [Line 227](docs/designs/belay-design.md#L227) (SQLite)
*   **Discrepancy Description:** "The library" is ambiguous.
*   **Rationale:** The sentence justifies the lock file.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid.
*   ***Proposed Edit:*** replace "The library reads" with "`rusqlite_migration` reads".

### [Issue 13] [`egm-style`] - Severity: Major
*   **Affected Scope:** [Line 380](docs/designs/belay-design.md#L380) (Choices table)
*   **Discrepancy Description:** The popularity claim has no evidence, and the lock file cost is not weighed.
*   **Rationale:** A reader cannot check the claim.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Checked the crates.io API on 2026-11-28. The table row in Issue 9 names the lock file.
*   ***Proposed Edit:***
    *   Location: line 226, append: `On 2026-11-28 crates.io showed version 2.9.0, last updated 2026-11-23, with 5.3 million downloads, 1.4 million of them recent.`

### [Issue 14] [`egm-style`, `egm-structural`, `egm-design`] - Severity: Major
*   **Affected Scope:** [Lines 57-61](docs/designs/belay-design.md#L57-L61) (Open Questions)
*   **Discrepancy Description:** The speed goal is not a goal, and the parity question has no due point.
*   **Rationale:** The parity answer is said to set a scope the plan already fixes.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid (D7).
*   ***Proposed Edit:***
    *   Change the three bullets to:

```markdown
* **Missing parity:** Which features present in one tool and missing from the other have caused trouble? An answer before the end of phase 1 can add to the first release. It does not block phase 1.
* **Measuring speed:** The author wants new tools to be quick to build. This is not a goal of this design, because it has no measure. One proposal is to time the construction of a small sample tool with one read command and one write command.
* **Mac data:** Do the stored project paths on the Mac match the new git scope rule? Only the Linux databases have been checked. Phase 2 answers this.
```

### [Issue 15] [`egm-design`] - Severity: Nit
*   **Affected Scope:** [Lines 155-160](docs/designs/belay-design.md#L155-L160)
*   **Discrepancy Description:** `<APP>_ROLE` and `<APP>_SESSION` are omitted.
*   **Rationale:** An implementer could drop them.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Checked: both tools support both variables.
*   ***Proposed Edit:*** line 155 starts `--role, else <APP>_ROLE, else an agent marker`. Line 160 becomes `The session comes from --session, else <APP>_SESSION. The command line then falls back to CLAUDE_CODE_SESSION_ID. Other adapters must pass session and author with each call.`

### [Issue 16] [`egm-design`] - Severity: Nit
*   **Affected Scope:** [Lines 129-147](docs/designs/belay-design.md#L129-L147)
*   **Discrepancy Description:** Exit 1 covers failure and `Findings`.
*   **Rationale:** A caller cannot tell them apart.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** One sentence resolves it.
*   ***Proposed Edit:*** add after the table: `On exit 1, a Findings status prints a result on standard output and no error. A failure prints an error on standard error.`

### [Issue 17] [`egm-style`] - Severity: Nit
*   **Affected Scope:** [Line 25](docs/designs/belay-design.md#L25)
*   **Discrepancy Description:** cairn's parse-error format is misdescribed.
*   **Rationale:** It does not depend on the terminal alone.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Checked in `cairn/docs/cli.md`.
*   ***Proposed Edit:*** `scree answers in plain text. cairn picks JSON or text from its environment and whether standard error is a terminal`

### [Issue 18] [`egm-style`] - Severity: Nit
*   **Affected Scope:** [Line 28](docs/designs/belay-design.md#L28)
*   **Discrepancy Description:** A shared gap is listed under "Difference today".
*   **Rationale:** It is not a difference.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Valid.
*   ***Proposed Edit:*** delete the row and add below the table: `Both tools also share a gap: neither skill shows a safe way to pass Markdown through a shell.`

### [Issue 19] [`egm-style`] - Severity: Nit
*   **Affected Scope:** [Lines 32](docs/designs/belay-design.md#L32) and [311](docs/designs/belay-design.md#L311)
*   **Discrepancy Description:** Predictions are stated as fact.
*   **Rationale:** They are untested.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Cheap.
*   ***Proposed Edit:*** "each one repeats" becomes "each one is likely to repeat", "adds" becomes "add", and "The tools drift again" becomes "The tools can drift again".

### [Issue 20] [`egm-structural`] - Severity: Nit
*   **Affected Scope:** [Lines 57-61](docs/designs/belay-design.md#L57-L61)
*   **Discrepancy Description:** Open Questions precedes the design.
*   **Rationale:** Readers meet questions first.
*   ***AI Suggestion:*** DECLINE
*   ***Justification:*** Position is preference. The missing step reference is fixed in Issue 14.

### [Issue 21] [`egm-structural`] - Severity: Nit
*   **Affected Scope:** Headings
*   **Discrepancy Description:** Heading names differ from the standard.
*   **Rationale:** Template checks would be easier.
*   ***AI Suggestion:*** DECLINE
*   ***Justification:*** The standard lists areas to cover as non-exhaustive examples and does not set heading names.

### [Issue 22] [`egm-structural`] - Severity: Nit
*   **Affected Scope:** [Lines 13](docs/designs/belay-design.md#L13) and [304](docs/designs/belay-design.md#L304)
*   **Discrepancy Description:** No repository links, and a partial path.
*   **Rationale:** A reader cannot find the artifacts.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** The path is cheap to complete. I am leaving links out because I have not confirmed the public URLs.
*   ***Proposed Edit:*** line 304 path becomes `~/.config/home-manager/modules/home/languages/ai/skills/maintainer-review/references/cairn.md`.

### [Issue 23] [`egm-style`] - Severity: Nit
*   **Affected Scope:** Lines 13, 44, 112, 252, 278, 354
*   **Discrepancy Description:** Unclear terms.
*   **Rationale:** Each can be read more than one way.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** Cheap.
*   ***Proposed Edit:***
    *   13: "must not rule it out" becomes "must keep identity optional so notectl can adopt it later".
    *   44: "Safe migration" becomes "Migration compatibility".
    *   112: "a movable future" becomes "a `Send` future".
    *   252: "Unanswered status" becomes "Result types without a declared status".
    *   278: "guided by instructions" becomes "guided by the instructions given to the model, which nothing enforces".
    *   354: handled by the new reason H in Issue 2.

### [Issue 24] [`egm-style`] - Severity: Nit
*   **Affected Scope:** [Line 65](docs/designs/belay-design.md#L65)
*   **Discrepancy Description:** Planned tests are described in the present tense.
*   **Rationale:** They read as existing coverage.
*   ***AI Suggestion:*** PROPOSE FIX
*   ***Justification:*** One sentence covers the section.
*   ***Proposed Edit:*** `This section describes planned behavior and tests. Names and signatures are illustrative. Nothing here has been compiled or prototyped.`

## Plan rows to align (outside this range, for Stage 9)

- Phase 1: add the argument pattern test and its exit criterion (Issues 1, 2, 10).
- Phase 1: `migrate.rs` and `Database::open` order (Issue 5), `belay-git` tests (Issue 4), clippy list (Issue 7), `IdentityArgs` variables (Issue 15).
- Phases 3 and 4: old binaries reading new rows (Issue 6), role agreement tests (Issue 7).
- Phase 1 workflows: pin by commit hash (Issue 1). Line 529 says "at the belay tag".
