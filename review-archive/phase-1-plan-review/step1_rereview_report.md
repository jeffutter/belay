Status: resolved

# Step 1 re-review

* **Target:** `docs/designs/belay-phase-1-plan.md`, lines 60-215
* **Reviewer:** `egm-codebase-details`, source checks only
* **Result:** 2 Blocker, 6 Major, 5 Nit

The reviewer found that both record tables, the role-limited command and the skill omissions match the source.

## Findings and proposed fixes

| Id | Severity | Finding | Proposed fix |
|---|---|---|---|
| B1 | Blocker | Nothing prints the inventory `--help`, so criterion 3 cannot run | Add `crates/belay-cli/examples/inventory.rs`, which includes the two tree files and prints help. The script builds and calls it |
| B2 | Blocker | Correct definitions fail the help comparison: cairn's `--role` default goes away, positionals with a file flag show as optional, and value names are unset | Add the first two to the allowed differences. Give `TextName` a `VALUE_NAME`, so `decision answer` keeps `TEXT` |
| M1 | Major | The script's accept rule passes a wrong path, panic or signal. `--help` in Rust is unclassified. `web status` cannot take a port | Check both `--version` outputs first. Fail on exit 101, 126, 127 or a signal. Help and version count as accepted. Pass port 0 only to lines that start a server |
| M1a | Major | A missing subcommand exits 2 without the clap trailer | **No change.** Run today, `scree criteria` and `cairn comment` both print `For more information, try` |
| M2 | Major | Wrong definitions can pass: no invalid value cases, a rejection for any reason counts, and `differs` is free text | Each reject case states its clap error kind, asserted in Rust. Require invalid value and repeat cases, and an accept case per recorded command. `differs` takes only the keys of the allowed differences, and `expect` is the new behavior |
| M3 | Major | Text resolution is built in Step 1 but tested in Step 2 | Move `tests/text.rs` to Step 1 and add a pass criterion. The limit applies to every source, after newline stripping |
| M4 | Major | Required clap settings are missing | Shared flags are `global`. `--json` conflicts with `--text`. `RepeatedText` groups allow multiple values. Only `PositionalText` and `TitlePositional` groups are required. `ByteSource` has id `path`, value name `PATH` and no group |
| M5 | Major | Step 1 types are only named | Copy the design's exit table into Step 1. `code() -> &'static str`, `exit() -> u8`, `http_status() -> u16`, `ErrorBody { code, message }`. `ToolInfo` fields are `&'static str`, with `human_role` optional |
| M6 | Major | Decision 5 has no Step 1 action | Add "Before the first commit": back up the ignored files, list them in `.gitignore`, start a history without them, and check it. Needs your go-ahead when run |
| N1 | Nit | Dependencies are not assigned to crates, and the script's JSON tool is missing | Assign them, add the test dependencies, and put `jq` in the dev shell |
| N2 | Nit | Two forms of `#[command(subcommand)]` exist | Require both. A hidden group sets `in_skill` false on its children |
| N3 | Nit | `skill --check` reads a path from the caller's directory | Mark both `skill` commands `needs_dir` |
| N4 | Nit | `web status` cannot take port 0 | Covered by M1 |
| N5 | Nit | The Rust test inherits `SCREE_*` and `CAIRN_*` | Run it with those cleared |
