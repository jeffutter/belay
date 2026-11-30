## What this proposes

belay is a Rust library of eight crates that gives command-line tools used by people and agents one contract for exit codes, error shapes, caller identity, output format, text input and git scoping. It also generates agent skill files and supplies SQLite, server discovery, test and packaging helpers. Tools keep their domain logic, dispatch and `main`, and conformance is checked by types, clippy lists and binary tests. belay is built and tagged first, then scree and cairn are ported without schema changes, dependents are updated, and a throwaway MCP trial checks that command logic is independent of the command line.

## How the existing system works, per this document

scree (ticket tracker) and cairn (document and diagram review tool) are separate Rust tools with SQLite databases, web interfaces, agent skills and Herdr mods, following one design written twice. They disagree on exit codes, JSON error nesting, parse error output, agent markers, default role, git scoping and skill guidance. Scripts, skills, workflows and extensions in a home-manager repository depend on current behavior, including one cairn reference that says to retry without the revision check on exit 6.

## Findings

Reviewer: comprehension (read the target document alone). No Blockers, 9 Major, 6 Nit.

1. **Major. Behavior change table (291-302) against 525 and 606.** Verification requires every difference from the captures to appear in this table, but the document implies changes the table omits. scree parse errors become JSON (25, 525), and scree gains the `invalid` code (503, 508). Line 228 changes cairn's migration transactions, and line 24 implies at least one tool's JSON error shape changes while only cairn's nesting is listed. A reader cannot tell whether the table is complete or which differences are defects.

2. **Major. Phase 0 step 2 (399) against Verification "Upgrade" (605).** Upgrade verification compares `list` output with "the saved captures", but phase 0 captures only `submit`, `comment list --wait`, `done` and `reorder`. Line 282 says only "current output". The `list` baseline is never produced.

3. **Major. "Git scope", `--project`, "project" (27, 38, 231-239).** The document never says what scope is used for: presumably tagging or filtering stored tickets and artifacts by repository, with the stored paths of line 491. "Its own project", "no scope" and `--project none` depend on this. What `--project` means is deferred to each tool without stating either current meaning.

4. **Major. "Human-side role" (151-161, 278).** The document explains how a role is resolved but not what it controls. The only clues are "a rule forbids the action" and `decision answer` being `human_only` (501). Without one sentence on what roles gate, the accepted MCP risk and the cairn default-role change cannot be judged.

5. **Major. Undefined project systems (30, 52, 289, 304, 576-580, 607).** "Herdr" and "Herdr mods", `ralph-scree`, `talus`, "ticket loops", `maintainer-review` and "extensions" are neither described nor linked, although migration and verification require stopping, reloading and testing them. "Revision check" is also undefined; its link to `--base` can only be inferred from line 576.

6. **Major. `tests/contract.rs` (441).** "The six format situations discussed in planning" are not in the document. An implementer cannot write these tests.

7. **Major. Open Questions, "Missing parity" (59).** The answer "sets the scope of the first release", but the plan already fixes that scope and tags v0.1.0 (394, 487). No phase says when the question is answered or what could change. "Parity" features are not illustrated.

8. **Major. "Choices within the plan" (368-390).** Several rows put two options in one cell with paired pros and cons, and the chosen option is often unnamed. Line 372 rejects "Layered crates, or one crate with features" in favor of "one crate per concern", with no explanation of how layered crates differ from the plan, which calls for eight. Lines 378-379 never say what was chosen. Line 376, "meant to choose the trait", is unintelligible as a rejection reason.

9. **Major. "MCP later" (278).** "Defaults to the agent role set at server start" can mean the default is always agent, or the default is whatever role the server was started with. Phase 6 tests role behavior (595), so this needs to be unambiguous.

10. **Nit. Results and `finish` (116-123, 457).** Each result states its warnings, yet `finish(result, warnings)` takes warnings separately. The second source is unexplained (perhaps for failed calls or adapter warnings).

11. **Nit. "Command records" (194-208).** "A command without a `#[belay(...)]` attribute fails to build" conflicts with the `Dep` variant in the example; only line 448 gives the subcommand exception. "Local process command" is never defined, and the examples (`tui`, `web`, `skill`) are the only guide.

12. **Nit. Server discovery (241-246, 481).** The section does not say which server is found (apparently the web or `serve` process) or why commands need it. "Limits 64 and 4096 bytes" does not say which message each bounds.

13. **Nit. Naming (119, 440).** `Report` names both the trait and the diagnostics value that implements it. The "second trait" (126) is named `Render` only at line 435.

14. **Nit. Phase numbering (280-289, 389).** The eight Migration steps use different numbering from phases 0-6, while "phase 6" and "phase 1" are cited before the phases are introduced.

15. **Nit. Unexplained references (34, 362, 394, 612).** "Reviewers" are unidentified, graphql-document-utils is not described, belay's repository path `human-ai-cli` is not reconciled with the name, and "EGM" is unexpanded.

No Blockers: every section could be paraphrased.
