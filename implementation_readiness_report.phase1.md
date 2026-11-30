# Stage 9: Implementation Readiness Test

* **Target:** `docs/designs/belay-phase-1-plan.md`, lines 59-337
* **Baseline:** `docs/designs/belay-design.md`. Source read at `~/src/scree` (v0.7.0) and `~/src/cairn` (v0.3.0)
* **Reviewers:** implementation readiness (IR), codebase details (CD), technical writing (ST). All completed
* **Result:** Fail

| Reviewer | Blocker | Major | Nit |
|---|---|---|---|
| IR | 8 | 10 | 2 |
| CD | 2 | 14 | 4 |
| ST | 2 | 9 | 4 |
| Total | 12 | 33 | 10 |

The counts include duplicates. These are the reviewers' claims and have not been separately verified. Reviewers did not run clap, nextest or Nix, and did not read the `rusqlite_migration` source.

## Overlap

| Topic | Ids |
|---|---|
| Step 1 needs step 2 types | IR-B1, CD-2 |
| `export` and `import` missing | IR-B2, CD-1 |
| Binary comparison cannot work as written | IR-B3, CD-3, CD-4, CD-5, ST-1 |
| Gate pass and fail rules | ST-1, ST-2 |
| `ByteSource` and text flag definitions | IR-B4, CD-11, ST-4 |
| nextest filter selects the wrong thing | IR-M9, CD-6, ST-6 |
| Sample cannot be built or written | IR-B6, IR-M2, CD-15, ST-10 |
| SQLite behavior | IR-B7, IR-M7, CD-7, CD-8, ST-8 |
| Skill generation | IR-B8, CD-14 |
| Service and tool Nix functions | IR-M3, CD-12, CD-13 |
| Missing file lists | CD-16, ST-9 |
| Discovery interface | IR-M6, CD-9 |

## Implementation readiness (IR)

### Blockers

* **IR-B1** (lines 67-73, 144, 164, 184). Step 1 cannot compile. `TextError` implements `Categorize` from step 2, and the return type of `values()` is unstated. Move `error.rs` and the identity types into step 1.
* **IR-B2** (93-117, 148-158, 168). scree v0.7.0 `export` and `import` (`scree/src/cli.rs:519-526`) lack records and argument types. Add rows, argument rules and `import` status behavior.
* **IR-B3** (73, 168-171). Rust cases have no format a shell script can run. `Usage:` is absent from some clap errors, blocking commands hang, and cairn rejects `--json --text` at runtime (`cairn/src/cli.rs:56-62`). Specify the case schema, rejection test, timeouts, allowed differences and binary paths.
* **IR-B4** (122-158). Several text arguments have no name `N`, so their `--<n>-file` flags are unknown. `HELP` is fixed per type while help differs by command. `ByteSource` lacks signatures and rules, including directories (`cairn/src/lib.rs:51-54`).
* **IR-B5** (182-215). `Style`, `Format`, `FormatReason`, `ResolveError`, `CliError`, `Cli`, `Globals`, `ErrorBody`, `Diagnostics` and others lack fields or types. Warning output, signals and exit table strings are unspecified.
* **IR-B6** (300). The sample's commands, schema, roles, errors and template are not given, nor how each conflict, refusal and timeout happens.
* **IR-B7** (232-255). `Error`, the database file name, `open_read_only` behavior and migration lock timeout are absent.
* **IR-B8** (266-270). `Skill` and `SkillCheck` types, reference layout, slot text and check output are absent. Existing templates use `{{reference}}` (`scree/src/skill.rs:75`).

### Major

* **IR-M1** (67, 290-300, 316). Root Nix outputs, checks, exports and source filters are unspecified.
* **IR-M2** (300, 308, 316). A flake rooted at `examples/sample` cannot see `../../crates`.
* **IR-M3** (291). `mkServiceModule` lacks a restart delay, platform PATH tails, `ExecStart` form and cairn's platform assertion.
* **IR-M4** (178, 228, 295). Part 3 needs `check-lints.sh`, which copies the sample from part 9.
* **IR-M5** (67, 180-296). Dependency versions, features, test harness and dev dependencies are absent.
* **IR-M6** (262). Discovery return and error types, bind timing and the second-claim message are open (`cairn/src/control.rs:82-112`).
* **IR-M7** (192-296). Several test files have few or no cases and expected results. scree migration 8 needs a function registered through `setup` (`scree/src/db.rs:87,109`).
* **IR-M8** (293-296). Workflow inputs, jobs, targets, secrets and document contents are undefined, and nothing runs the sample in CI.
* **IR-M9** (320). `cargo nextest run -p belay-cli inventory` filters test names. Use `--test inventory`.
* **IR-M10** (306-307). The filtered history has no procedure, tracking branch or check before the push. A mistake cannot be undone.

### Nits

* **IR-N1** (261). `detect` has no return signature. The submodule change removes the check at `scree/src/scope.rs:84-88`.
* **IR-N2** (141). The reserved id test omits `db`, `role`, `author` and `session`.

## Codebase details (CD)

Header revisions differ from the checkouts: scree 0.7.0 and cairn 0.3.0. cairn still does not refuse a newer database (`cairn/src/db.rs:137-191`).

### Blockers

* **CD-1** (93-105, 146-171). `export` and `import` are missing (`scree/src/cli.rs:196-208, 520-526`, `scree/src/lib.rs:340-366`). Suggested records: `export` reads, dir and `import` writes, dir, both in the skill. Add cases for `ID` and `--all`. An `import` with skips exits 1.
* **CD-2** (67-71, 144, 164). Step 1 needs `error.rs` and identity types from step 2.

### Major

* **CD-3** (170). Value errors print no `Usage:` line (`cairn/src/cli.rs:170, 229`, `scree/src/cli.rs:15`). Match clap's `For more information, try` trailer and test each error kind.
* **CD-4** (73, 169-170). Accepted lines can block, or sweep real worktrees by working directory (`scree/src/lib.rs:231`). Specify cleared variables, temporary directory and database, input, ports and timeouts.
* **CD-5** (164, 169-171). scree rejects `--json --text` in clap (`scree/src/cli.rs:31-36`) and cairn rejects it later. Choose one and list it, with the new terminal and empty input errors.
* **CD-6** (320). Use `--test inventory`.
* **CD-7** (233-255). scree migration 008 calls the Rust function `uuid_v7` (`scree/src/db.rs:87, 109-117`). `setup` must register it and rusqlite needs the `functions` feature. cairn's `setup` keeps `auto_vacuum` only at version 0 (`cairn/src/db.rs:127-133`).
* **CD-8** (235-239). The tools differ when HOME and XDG are unset (`scree/src/db.rs:40-44`, `cairn/src/config.rs:24`). Choose, and define read-only opening.
* **CD-9** (262). One async `serve` cannot report a successful bind before looping (`cairn/src/control.rs:96-139`). Split bind from answering, and state the lock file and mode.
* **CD-10** (215, 221). Both servers handle SIGINT and SIGTERM and exit 0 on a multi-thread runtime. Say whether they use `run_async`.
* **CD-11** (138, 158). `ByteSource` lacks return types and rules for `-`, directories and oversize input (`cairn/src/lib.rs:35-69`).
* **CD-12** (291). Only scree sets `RestartSec`. PATH tails differ by OS (`scree/nix/home-module.nix:60-90`, `cairn/nix/home-module.nix:63-91`).
* **CD-13** (290). `mkTool` omits mold flags, clang, libiconv, `strictDeps`, `doCheck` and how Herdr mods receive the binary.
* **CD-14** (266-271). The tools differ in header spacing and unreadable file handling (`scree/src/skill.rs:45,52`, `cairn/src/skill.rs:40,55-58`).
* **CD-15** (293-316). Copied workflows check only the repository root. Define the sample's source root, CI job and `env-command` format.
* **CD-16** (180-284). `belay-git`, `belay-discovery`, `belay-test` and several manifests lack file entries.

### Nits

* **CD-17** (112). `get --out` writes files (`cairn/src/lib.rs:500-536`) but is recorded `reads`.
* **CD-18** (226). The lint list misses `clap::Error::exit`, `try_parse`, `parse_from` and `std::env::args_os`.
* **CD-19** (284). Piped output is already JSON, so the marker check cannot fail.
* **CD-20** (213). State that non-UTF-8 variables are skipped (`scree/src/identity.rs:35-38`).

## Technical writing (ST)

### Blockers

* **ST-1** (168-172). Criterion 3 requires agreement on every case, while criterion 4 allows differences and omits the terminal refusal. State which cases the old binaries may fail.
* **ST-2** (61, 172). Which failed criteria stop the project is unstated, and "workaround" does not cover records (design 438, 457).

### Major

* **ST-3** (91, 104). The `web` record conflicts with the rule for variants with a subcommand.
* **ST-4** (130-143). "Each type" and "Rules" include `ByteSource`, which does no trimming. Hyphen-leading values are not stated (design 200).
* **ST-5** (73, 169-170). "Current" builds name no revision.
* **ST-6** (173, 320). Use `--test inventory`.
* **ST-7** (209, 218). "Warnings from the result only" conflicts with `warn`. "Earlier draft" is undefined.
* **ST-8** (255). The concurrent migration test has no expected outcome.
* **ST-9** (257-282). Three crate sections list no files (design 452).
* **ST-10** (300-301). No command is named for the conflict, refusal or timeout.
* **ST-11** (325-337). Finding ids have no source or link.

### Nits

* **ST-12** (93-115). `dir` and `hidden` differ from the attribute keys.
* **ST-13** (177). "Each row" refers to subsections, several without tests.
* **ST-14** (284-291). Expected format results, "mod checks" and the restart setting are unclear.
* **ST-15** (309). The parity question has no recipient or follow-up.
