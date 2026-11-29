# belay plan notes

Input for the per-phase plans of [belay-design.md](belay-design.md). The draft below is an earlier file-level plan. Parts of it are wrong, and where it disagrees with the design, the design wins.

## Open review findings

Finding IDs are defined in the [implementation readiness report](../../implementation_readiness_report.md).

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

B5, B6, B7 and B9 are decided in the design. Phase 1 still has to write the shared API signatures (B5) and assign a record to each command (B6).

## Earlier file-level draft

Work happens in the order of the phases below. belay is complete and tagged before either port starts. Paths in phase 1 are relative to the belay repository (today `~/src/human-ai-cli`), in phase 3 to `~/src/scree`, in phase 4 to `~/src/cairn` and in phase 5 to `~/.config/home-manager`. The file lists reflect scree 0.5.0 and cairn 0.2.1. Check them again before each port.

### Phase 0: prepare

1. On both machines, record `scree --version`, `cairn --version`, `PRAGMA user_version` of both databases and any running `serve` or `web` processes. Back up each database with `sqlite3 <db> ".backup <copy>"`.
2. In each tool, save standard output, standard error and exit code for `cairn submit`, `cairn comment list --wait`, `scree done` and `scree reorder`, in success and failure cases, for comparison after the port.
3. **`cairn/src/db.rs`** (modify): refuse a database whose `user_version` exceeds 3, before any pragma or migration writes. Add a test. Release cairn and install it everywhere.

### Phase 1: belay

#### Repository files (create)

| File | Contents and reason |
|---|---|
| `Cargo.toml` | Workspace of the eight crates. Shared version `0.1.0`, edition 2024, `license = "MIT"`, shared dependency versions: `clap` 4.6, `rusqlite` 0.43 (bundled), `rusqlite_migration` 2.9, `serde`, `serde_json`, `thiserror` 2, `sha2` 0.11, `tokio` 1, `syn`, `quote`, `proc-macro2`; tests: `trybuild`, `assert_cmd`, `insta`, `tempfile` |
| `Cargo.lock` | Generated |
| `LICENSE` | MIT |
| `README.md` | What belay is, how a tool adopts it, the contract tables |
| `docs/contract.md` | Exit, error, identity, format, text input and scope rules. The single written source |
| `docs/adopting.md` | Steps for a new tool, including the clippy list and flake wiring |
| `AGENTS.md`, `CLAUDE.md` | Build and test commands and the design rules |
| `.gitignore` | `target`, `result`, editor swap files |
| `flake.nix`, `flake.lock`, `.envrc` | Dev shell (stable Rust, nextest, clippy, rustfmt, cargo-release), checks, and `lib` exports from `nix/` |
| `release.toml` | One shared version, tag `v{{version}}`, `publish = false` |
| `nix/mk-tool.nix` | `mkTool { pkgs, crane, src, pname, commonArgs ? {}, nextestArgs ? "", nativeCheckInputs ? [] }` returning `package`, `skill` (runs `skill` then `skill --check`) and `checks` (build, clippy, fmt, nextest) |
| `nix/mk-launchd-module.nix` | `mkLaunchdModule { self, service, pname, subcommand, defaultPort, description, extraEnvironment ? pkgs: {} }`. Options `enable`, `package`, `port`, `extraArgs`. Sets `<APP>_DB` and logs. Asserts macOS |
| `.github/workflows/ci.yml` | belay's own CI: `nix flake check` on Linux and macOS, the dependency check and the consumer proof |
| `.github/workflows/audit.yml` | belay's own audit |
| `.github/workflows/rust-ci.yml`, `rust-audit.yml`, `rust-release.yml` | Reusable workflows copied from the tools' current ones. `rust-release.yml` takes an optional `env-command` input that writes build variables, for cairn's embedded assets |
| `scripts/check-core-deps.sh` | Fails if `cargo tree -p belay-core -e normal` lists `clap`, `axum`, `rmcp` or `tokio`. `--self-test` adds a violation in a temporary copy and expects failure |

Each crate has a `Cargo.toml` with only the dependencies in the crate table.

#### `belay-core` (create, under `crates/belay-core/`)

| File | API and behavior |
|---|---|
| `src/lib.rs` | Re-exports, including the `Specs` and `Report` derives from `belay-macros` |
| `src/error.rs` | `enum Category { Failure, Usage, NotFound, Invalid, Refused, Conflict, Storage, Busy }` with `code()`, `exit()`, `http_status()`. `trait Categorize: std::error::Error { fn category(&self) -> Category; }`. `ErrorBody { code, message }` serialized as `{"error":{...}}`. The message includes the cause chain |
| `src/exit.rs` | `EXIT_TABLE`: rows of number, code strings, default meaning, default advice. Includes 6 as retired and 7 as timeout |
| `src/report.rs` | `enum Status { Done, TimedOut, Findings }` (exit 0, 7, 1). `struct Warning(String)`. `trait Report` with `status` and `warnings`, no defaults |
| `src/render.rs` | `trait Render { fn text(&self, style: &Style) -> String; fn raw(&self) -> Option<&[u8]>; }`. `Style { color: bool }`. No defaults. `raw` returning bytes means they are written unchanged in both formats |
| `src/identity.rs` | `ToolInfo { name, env_prefix, human_role: Option, version }`. `enum Role { Agent, Human }`; `label(tool)` returns `agent` or the tool's name. `AGENT_MARKERS`. `Facts { role_flag, author_flag, session_flag, env, stdin_tty, stdout_tty, claude_session_fallback: bool }`. `resolve(tool, facts) -> Option<Caller { role, role_reason, author, session, session_explicit }>`, `None` when the tool declares no human role. Empty strings are unset |
| `src/format.rs` | `decide(json, text, tool, env, is_tty) -> Result<(Format, Reason), Error>`, the four rules |
| `src/spec.rs` | `CommandSpec { path, mcp, roles: RolesAllowed (Any, HumanOnly, AgentOnly), needs_dir, writes, in_skill, local }`. `trait Specs { fn specs(prefix) -> Vec<CommandSpec>; }` |
| `src/progress.rs` | `trait Progress: Send + Sync { fn report(&self, done: u64, total: Option<u64>, message: &str); }` and `NoProgress` |
| `src/diagnostics.rs` | `Report` value: role and reason, format and reason, database path, schema version, scope, server, plus tool fields. Implements `Report`, `Render`, `Serialize` |
| `tests/contract.rs` | Table tests for exits, role resolution and format rules, including the six format situations discussed in planning |

#### `belay-macros` (create, under `crates/belay-macros/`)

| File | API and behavior |
|---|---|
| `src/lib.rs` | `#[proc_macro_derive(Specs, attributes(belay))]` and `#[proc_macro_derive(Report, attributes(report))]` |
| `src/specs.rs` | Every variant needs `#[belay(...)]` or `#[command(subcommand)]`. Keys: `mcp`, `writes`, `reads`, `needs_dir`, `human_only`, `agent_only`, `hidden_from_skill`, `local`. At least one of `reads`, `writes` or `local`. Default: no MCP, shown in skill. Names: kebab case, `#[command(name = "...")]`. Any other `clap` naming attribute (`rename_all`, `flatten`, aliases as names) is a compile error |
| `src/report.rs` | Only `#[report(done)]`: status `Done`, no warnings. A derive without it is a compile error |
| `tests/specs.rs` | Compares generated paths with the walked `clap` tree, including nested enums and optional subcommands |
| `tests/ui.rs`, `tests/ui/*.rs`, `tests/ui/*.stderr` | `trybuild` cases: missing attribute, unsupported naming, derive without `report(done)` |

#### `belay-cli` (create, under `crates/belay-cli/`)

| File | API and behavior |
|---|---|
| `src/lib.rs` | `Cli<T>`: built from `ToolInfo`. The tool's `main` calls `parse::<Args>()`, then `finish(result, warnings)` to get an `ExitCode` |
| `src/parse.rs` | Removes empty `<APP>_*` variables before threads start, parses with `try_parse`, turns parse errors into `usage` errors in the decided format, reading `--json` and `--text` from raw arguments. Help and version exit 0 |
| `src/global.rs` | Two groups to flatten, with `<APP>_` variables: `GlobalArgs` (`--db`, `--json`, `--text`) and `IdentityArgs` (`--role`, taking `agent` or the tool's human name, `--author`, `--session`). `facts()` gathers environment and terminal state |
| `src/text.rs` | `trait TextName { const NAME; const HELP; const LIMIT: u64; }` with a `text_name!` macro. `TextArg<N>` (flag pair, optional), `PositionalText<N>` (positional or `--name-file`, exactly one), `RepeatedText<N>` (ordered by argument index). `resolve(&mut Stdin) -> String` applies every input rule. A second `-` is a usage error |
| `src/output.rs` | `finish`: prints value as JSON or text or raw, warnings as `warning: <message>` on standard error, errors in contract form, exit from category or status. Broken pipe ends quietly |
| `src/run_async.rs` | Runs a future on a current-thread runtime; interrupt drops it and the process then ends by the interrupt signal, which adds no exit number to the contract |
| `src/lints/clippy.toml` | The list each tool copies: `std::process::exit`, `clap::Parser::parse`, `std::env::var`, `std::env::var_os`, `std::env::current_dir`, `std::io::stdin`, `print!`, `println!`, `eprint!`, `eprintln!`. Adapters and server logging carry `#[allow]` with a reason |
| `tests/no_identity.rs` | A test tool without identity: no identity flags, and format and parse errors still follow the contract. The sample tool covers the case with identity |
| `tests/text.rs`, `tests/output.rs`, `tests/parse.rs` | Input rules with backticks, `$()`, both quote types, nested fences and a non-UTF-8 case; exits and shapes; parse errors |

#### `belay-skill`, `belay-sqlite`, `belay-git`, `belay-discovery`, `belay-test` (create)

| File | API and behavior |
|---|---|
| `crates/belay-skill/src/lib.rs` | `Skill { tool, description, template, slots, command, specs, advice }`; `generate()`; `check(path) -> SkillCheck` (status `Findings` when stale). Frontmatter: `name`, `description`, `<name>_version`, `hash`; one blank line after it |
| `crates/belay-skill/src/reference.rs` | Command reference from the `clap` tree: global flags, each shown command with usage, help, values, defaults and variables, then the exit table |
| `crates/belay-skill/src/template.rs` | Single-pass `{{slot}}` fill; unknown or unused slot is an error. A built-in `input` slot holds the heredoc guidance |
| `crates/belay-skill/src/testing.rs` | `assert_prose_parses(skill)`: reads `<name> ...` lines in fences, indented blocks and heredoc openers, parses each, fails on zero |
| `crates/belay-skill/tests/skill.rs` | Snapshot, check, slots and prose cases |
| `crates/belay-sqlite/src/lib.rs` | Re-exports `rusqlite`. `resolve_path(tool, flag, env)`. `Database { path, migrations, before_migrate: fn }`; `open()`; `open_read_only()`; `schema_version()`; `write(conn, f)`; `Error` implementing `Categorize` (`Busy` for locked, else `Storage`, newer schema `Storage`) |
| `crates/belay-sqlite/src/migrate.rs` | Exclusive lock on `<db>.migrate.lock`, then `to_latest`. Skips the lock when already current |
| `crates/belay-sqlite/tests/migrate.rs` | Fresh, upgrade from each version, newer refused, two processes upgrading a non-repeatable step at once |
| `crates/belay-git/src/lib.rs` | `enum Scope { None, Checkout { root }, Worktree { root, worktree } }`; `detect(dir)`; canonical paths. Starts from `scree/src/scope.rs`, with submodules as projects |
| `crates/belay-git/tests/scope.rs` | Submodule, bare, separate git directory, linked worktree, linked worktree of a submodule, symlinked path |
| `crates/belay-discovery/src/lib.rs` | `Status<T> { version, pid, #[serde(flatten)] app: T }`; `Claim::acquire(db)`; `Claim::serve(status) -> future`; blocking `query::<T>(db)`. Limits 64 and 4096 bytes, 2 seconds. Starts from `cairn/src/control.rs` |
| `crates/belay-discovery/tests/discovery.rs` | Second server refused, stale socket replaced, non-socket left alone, oversized and stalled peers |
| `crates/belay-test/src/lib.rs` | `check_binary(Binary { path, tool, missing_flag_command })`, which works for tools with or without identity: parse error shape and exit 2, format under each marker, `--json` and `--text`, `skill --check` on stale and current files. Scrubs inherited variables |
| `crates/belay-test/src/assert.rs` | `assert_error(output, category)`, `assert_status(output, status)` |
| `examples/sample/Cargo.toml`, `src/main.rs`, `skill/template.md`, `skill/purpose.md`, `tests/contract.rs`, `flake.nix`, `flake.lock`, `clippy.toml` | A two-command tool (one read, one write) that uses every crate. It consumes belay by git revision in its flake to prove Nix, plain `cargo` and CI builds |

Phase 1 ends when checks pass on Linux and macOS, the sample builds from the git dependency, the repository is public on GitHub as `jeffutter/belay` and `v0.1.0` is tagged. Creating and pushing the public repository needs the author's go-ahead at that time.

### Phase 2: check stored paths

On both machines, run `belay-git` detection over every stored `root_path`, `worktree_path`, `project_root` and `worktree`, read-only. If any stored value differs from the new result, stop and decide how to migrate it before porting.

### Phase 3: port scree (on a branch, no schema change)

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock` | Add belay crates by tag; take `rusqlite` from `belay-sqlite`; drop `sha2` |
| `clippy.toml` (create) | belay's list |
| `src/main.rs` | Use `belay_cli`: parse, build caller and context, finish. Remove the empty-variable code and `unsafe` |
| `src/lib.rs` | Dispatch builds input types, resolves text arguments and calls logic. Remove `Outcome`, `text_arg`, `check_single_stdin`, `emit`. Add `doctor`. `Done` head lookup stays in the adapter and passes commit links in. Bare command keeps help with exit 2 |
| `src/cli.rs` | Flatten `GlobalArgs` and `IdentityArgs`; derive `Specs` on every command enum (`decision answer` is `human_only`; `tui`, `web`, `skill` are `local`); use `TextArg` types for description, plan, handoff, evidence, rationale, `PositionalText` for comment body, abandon reason, criterion, question and answer, `RepeatedText` for criteria and options; title keeps inline and `-`. Limit 1 MiB. Remove `Status`, `ForWho`, `NewStatus` |
| `src/types.rs` (create) | `Status`, `ForWho`, `NewStatus`, `Place`, `ScopeSelection`, `ListQuery`, `NextQuery` without `clap` |
| `src/ticket.rs`, `src/decision.rs` | Take the new types. Stop trimming stored title, criterion, comment, question and answer text; keep blank checks. Map each error to `Invalid` (self-references, unusable paths) or `Refused` (all other rules) |
| `src/sweep.rs` | Take `ScopeSelection`; return warnings instead of printing; sweep result implements `Report` (`Findings` when unclean) |
| `src/actions.rs`, `src/project.rs`, `src/graph.rs`, `src/watch.rs` | New types, error variants and caller record. Graph Mermaid output becomes a raw result |
| `src/model.rs` | Implement `Report` (`report(done)`) on result types |
| `src/output.rs` | Keep text renderers as `Render` implementations; remove format decision and JSON helper |
| `src/error.rs` | Add `Invalid`; implement `Categorize`; split database errors into storage and busy; remove the local exit table |
| `src/identity.rs` | Replace with `ToolInfo` (`scree`, `SCREE`, `human`) and a thin wrapper over belay's caller |
| `src/db.rs` | Keep the seven migrations as a `belay_sqlite::Database`; delete path and migration code |
| `src/scope.rs` | Keep `head`, `resolve_commit`, `for_write`; use `belay_git::detect` |
| `src/skill.rs` | Supply template, slots, omissions through records and advice to `belay-skill` |
| `src/tui/mod.rs`, `effects.rs`, `state.rs`, `view.rs`, `theme.rs` | Import types from `types.rs`; use caller record and new errors |
| `src/web/mod.rs` | Force the human role as today; serve discovery as a task |
| `src/web/control.rs` | Reduce to the status fields (`port`, `url`) and calls to `belay-discovery` |
| `src/web/error.rs` | Statuses and codes from `Category`; busy stays 503 |
| `src/web/handlers.rs`, `create.rs`, `config.rs`, `guard.rs`, `sse.rs`, `state.rs`, `scope.rs`, `test_routes.rs` | New types and error variants; `#[allow]` on server logging |
| `src/web/pages/board.rs`, `create.rs`, `decisions.rs`, `graph.rs`, `ledger.rs`, `list.rs`, `ticket.rs`, `src/web/view/mod.rs`, `layout.rs`, `picker.rs` | Imports of moved types and errors |
| `tests/common/mod.rs` | Scrub all four markers; use `belay-test` helpers |
| `tests/cli.rs`, `commits.rs`, `criteria.rs`, `decisions.rs`, `dependencies.rs`, `graph.rs`, `lifecycle.rs`, `ordering.rs`, `scope.rs`, `skill.rs`, `spawn.rs`, `stale.rs`, `statuses.rs`, `subtasks.rs`, `sweep.rs`, `web.rs`, `web_live.rs` | Update for exit 8, `invalid`, format rules, untrimmed text, new types and submodule scope |
| `tests/contract.rs` (create) | `check_binary` plus a real conflict and refusal |
| `tests/golden.rs`, `tests/golden/*` | Regenerate only where output changed; review the diff |
| `src/snapshots/*skill*.snap`, `src/tui/snapshots/*.snap` | Skill snapshot changes; TUI snapshots must not change |
| `skill/template.md`, `purpose.md`, `workflow.md`, `scoping.md`, `output.md`, `human-tickets.md` | Add the input slot; replace quoted multi-line examples with heredocs and file flags; state format and exit rules |
| `herdr/scree/mods/scree/main.js`, `scree.test.mjs` | Handle `invalid`, `storage`, `busy`; parse errors are now JSON |
| `herdr/README.md`, `herdr/scree/RECIPE.md` | Same contract notes |
| `flake.nix`, `flake.lock` | Use `mkTool` and `mkLaunchdModule`; keep the Herdr mod and demo shell |
| `nix/home-module.nix` | Call the generator, keeping `services.scree-web`, port 7733 and the git `PATH` |
| `.github/workflows/ci.yml`, `audit.yml`, `cd.yml` | Call the reusable workflows at the belay tag |
| `README.md`, `AGENTS.md`, `GLOSSARY.md`, `docs/cli.md`, `docs/skill.md`, `docs/architecture.md`, `docs/data-model.md`, `docs/tui.md`, `docs/web-ui.md`, `docs/adr/0004-web-server-contract.md`, `docs/adr/0005-find-the-web-server-through-a-unix-socket.md`, `demo/seed.sh` | Update behavior, module map and examples |
| `docs/adr/0006-adopt-belay.md` (create) | Record the decision and behavior changes |
| `demo/env.sh` | Unset the two added agent markers so recordings behave the same. Check each `demo/scenes/*.tape` that relies on output format |

Expected unchanged in scree: `src/migrations/*.sql`, `src/tui/markdown.rs`, `terminal.rs`, `widgets.rs`, `src/web/assets.rs`, `src/web/assets/*`, `src/web/view/components.rs`, `graph_svg.rs`, `markdown.rs`, `ticket_row.rs`, the other documents and Herdr mod files. If the compiler requires an import change in one, make only that change.

### Phase 4: port cairn (on a branch, no schema change)

| File | Change |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `clippy.toml` (create) | As for scree; drop `sha2` only if nothing besides the skill uses it |
| `src/main.rs`, `src/lib.rs` | Use `belay_cli`; move `submit` inference and scoping into `artifact.rs` behind a typed source (bytes, file or directory); adapter reads stdin and the directory; `view` and `get` raw output; add `doctor`; wait runs through `run_async` |
| `src/cli.rs` | `GlobalArgs`, `IdentityArgs`, `Specs`, `PositionalText` for the comment body (limit 64 KiB). `--project none`; remove `Role`, `Context`, `parse` |
| `src/context.rs` (create) | `Ctx` holding the caller record, database path and project |
| `src/types.rs` (create) | Value types that logic took from `cli.rs`, including line ranges, without `clap` |
| `src/artifact.rs`, `src/comments.rs` | Take `Ctx`; `comments::wait` becomes async, opens or borrows a connection per check and holds none across `.await` |
| `src/bundle.rs`, `diagram.rs`, `embeds.rs`, `ids.rs`, `kind.rs`, `limits.rs`, `sections.rs` | Use `Invalid` in place of `Rejected` and the new error type |
| `src/error.rs` | `Invalid`, `Refused`, `Storage`, `Busy`; implement `Categorize`; delete local exit table |
| `src/output.rs` | `Render` and `Report` implementations; delete format code |
| `src/api.rs` | New codes in problem+json; role parsing through belay; replace the separate wait loop with the async logic, keeping its 300 second ceiling |
| `src/ui.rs` | Build the reviewer `Ctx`; use new errors |
| `src/ui/app.js` | Update any code string it compares |
| `src/serve.rs`, `src/control.rs` | Status fields `ui`, `content`, `ui_port`, `content_port` over `belay-discovery` |
| `src/db.rs` | Three schema constants as migrations; `auto_vacuum` and `synchronous` in `before_migrate`; replace the test that only this module opens connections with one that only this module and `belay-sqlite` do |
| `src/config.rs` (delete) | Path resolution moves to `belay-sqlite` |
| `src/scope.rs` | Keep selection and filters; use `belay_git::detect` |
| `src/skill.rs` | Supply parts to `belay-skill` |
| `build.rs` | No change expected; confirm after the Nix switch |
| `tests/cli.rs`, `tests/embeds.rs`, `tests/contract.rs` (create) | Exits 5, 7, 8; nested errors; `CAIRN_AUTHOR`; terminal role; real conflict, refusal and timeout; wait cancellation |
| `src/snapshots/cairn__skill__tests__full_output_snapshot.snap` | Regenerate and review |
| `skill/template.md`, `purpose.md`, `workflow.md`, `serve.md`, `kinds.md`, `embeds.md`, `sections.md` | Input slot, exits 5 and 7, format text, heredocs |
| `herdr/cairn/mods/cairn/main.js`, `herdr/cairn/RECIPE.md`, `herdr/README.md` | Nested errors; `CAIRN_AUTHOR` comment |
| `flake.nix`, `flake.lock`, `nix/home-module.nix` | Generators, keeping `services.cairn`, port 7878 and embedded asset variables |
| `release.toml`, `.github/workflows/ci.yml`, `audit.yml`, `cd.yml` | Reusable workflows; keep version replacements |
| `README.md`, `AGENTS.md`, `GLOSSARY.md`, `docs/README.md`, `docs/cli.md`, `docs/api.md`, `docs/openapi.json`, `docs/skill.md`, `docs/architecture.md`, `docs/data-model.md`, `docs/web-ui.md`, `docs/adr/0009-find-the-server-through-a-unix-socket.md` | Update contract text; regenerate OpenAPI |
| `docs/adr/0010-adopt-belay.md` (create) | Record the decision and behavior changes |

Expected unchanged in cairn: `src/ui/style.css`, `herdr/cairn/mods/cairn/mod.json`, `placement.test.mjs`, ADRs 0001 to 0008 and `docs/agents/issue-tracker.md`.

### Phase 5: release and update dependents

Release both tools, then change home-manager in one commit.

| File | Change |
|---|---|
| `flake.nix`, `flake.lock` | New scree and cairn tags |
| `modules/home/languages/ai/skills/maintainer-review/references/cairn.md` | On exit 5, run `cairn get`, compare, then retry with the new `--base`. Never drop `--base`. Correct the timeout note to exit 7 |
| `modules/home/languages/ai/skills/scree-execute/SKILL.md`, `scree-planner/SKILL.md` | Heredocs or file flags for multi-line text; exit 8 |
| `modules/home/languages/ai/workflows/ralph-scree-loop.js`, `talus-loop.js` | Same input and format notes |
| `modules/home/languages/ai/pi-extensions/ralph-scree/index.ts` | Prompt text and error handling for the new codes |
| `modules/home/languages/ai/pi-extensions/talus/index.ts`, `talus/README.md`, `workflows/talus/talus-claude.sh` | Verify every call passes `--json` where output is parsed; change only what fails |
| `modules/home/languages/ai.nix`, `modules/home/darwin.nix` | Expected unchanged; confirm by building |

Then, on each machine: stop ticket loops, run `~/bin/rebuild`, restart manual servers and reload Herdr mods and agent sessions.

### Phase 6: MCP trial

Runs after both tools are ported and released. The code lives on a branch named `mcp-trial` in each tool and is not merged.

| File | Change |
|---|---|
| `scree/Cargo.toml`, `scree/examples/mcp_trial.rs` (trial branch) | `rmcp` as a development dependency. A stdio server that offers `done`, reusing logic, records and error categories |
| `cairn/Cargo.toml`, `cairn/examples/mcp_trial.rs` (trial branch) | The same for `submit` |
| belay `docs/mcp-trial.md` (create, merged) | Results and the decision whether to build MCP adapters |

* **Passes if:** command logic files have no changes on the trial branches; MCP and command-line results match for success, a validation failure, a refusal, each role including a per-call override, and a missing directory.
* **Comparison:** five fixed agent tasks per tool, each run through the command line and through MCP, counting usage errors, retries, mishandled errors and damaged Markdown. Because each tool offers one command in the trial, each task's other steps use the command line in both runs.
* **If it fails:** record which boundary was wrong and open follow-up work in belay.

### Verification Plan

* **Build:** `nix flake check` in belay, scree, cairn and the sample, on Linux and macOS.
* **Unit and contract tests:** `cargo nextest run` in each repository, including `check_binary` and the real conflict, refusal and timeout cases.
* **Lint:** `cargo clippy --all-targets -- -D warnings` with the shared list. For each listed call, add it once on purpose and see clippy fail.
* **Dependency boundary:** `scripts/check-core-deps.sh` and its `--self-test`.
* **Upgrade:** open copies of the backed-up databases with the new binaries; compare row counts and `list` output with the saved captures. Check old binaries still open them.
* **Behavior:** compare the phase 0 captures; every difference must appear in the behavior change table.
* **Consumers:** run one ticket through `ralph-scree-loop`, one `talus` start, one maintainer-review publish with a stale base, and each Herdr mod write.
* **Skill:** `skill --check` passes on the installed files; read both snapshot diffs.
