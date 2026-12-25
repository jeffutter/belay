# Working on belay

belay is a library for command-line tools. [README.md](README.md) says what it is, [docs/contract.md](docs/contract.md) says how a tool behaves, and [docs/adopting.md](docs/adopting.md) says how a tool uses it. When you change behavior that these describe, change them in the same commit.

## Build, test and check

Run commands from the repository root. Nix sees only files that git knows about, so `git add` a new file before any `nix` command.

| What | Command |
|---|---|
| Every library check in Nix: build, clippy, format, documentation, tests, doc tests, core dependencies, service module, `mkTool` | `nix flake check` |
| Every sample check in Nix | `nix flake check ./examples/sample` |
| Library tests | `nix develop -c cargo nextest run` and `nix develop -c cargo test --doc` |
| Sample tests | `nix develop -c cargo nextest run --manifest-path examples/sample/Cargo.toml` |
| Sample build with the lock file as it is | `nix develop -c cargo build --locked --manifest-path examples/sample/Cargo.toml` |
| Lints | `nix develop -c cargo clippy --all-targets -- -D warnings` |
| Format | `nix develop -c cargo fmt --check`, and again with `--manifest-path examples/sample/Cargo.toml` |
| The sample against the library in the work tree | `nix develop -c scripts/sample-current.sh` |
| Every lint list entry makes clippy fail | `nix develop -c scripts/check-lints.sh` |
| `belay-core` has no adapter dependency | `nix develop -c scripts/check-core-deps.sh` |
| The cargo and script checks above, as a hook before each commit and push | `lefthook install` once, then `git commit` and `git push` |

`sample-current.sh` and `check-core-deps.sh` each take `--self-test`, which shows that the check can fail.

[lefthook](https://github.com/evilmartians/lefthook) runs the hooks, and `lefthook.yml` holds the commands. The development shell puts `lefthook` on the `PATH`, so run `lefthook install` once after cloning. A commit gets `rustfmt` on the staged Rust files and no others, staged again when they change, then `cargo clippy` for the workspace they belong to. A push gets `cargo fmt --check` for both workspaces, `cargo clippy` for both, the library's tests and doc tests, the sample's tests, the documentation, then `check-lints.sh`, `check-core-deps.sh` and `sample-current.sh`. That took 31 seconds on a warm `target` directory.

Lefthook picks its commands from the files in the pushed range, so `lefthook run pre-push --force` runs all of them now. The hooks build into the local `target` directory, so `nix flake check` stays the full gate.

* Name the sample flake as `./examples/sample`. It reads files above its own directory, which a `path:` reference leaves out.
* `check-core-deps.sh` runs cargo offline. Outside a Nix build, run `nix develop -c cargo fetch --locked` first.
* The expected compiler messages in `crates/belay-macros/tests/ui/` depend on the toolchain of the development shell.

CI (`.github/workflows/ci.yml`) runs the two flake checks, `nix build` of the sample, the sample build with cargo, `sample-current.sh` with and without `--self-test`, `check-lints.sh`, and the self-test of `check-core-deps.sh`.

## Crate layout

The crates are in `crates/`. These are their normal dependencies; each `Cargo.toml` also names its test dependencies. Add a version to `[workspace.dependencies]` in the root `Cargo.toml`.

| Crate | May depend on |
|---|---|
| `belay-core` | `belay-macros`, `serde`, `serde_json`, `thiserror` |
| `belay-macros` | `heck`, `proc-macro2`, `quote`, `syn` |
| `belay-cli` | `belay-core`, `clap`, `clap_complete`, `console`, `indicatif`, `rustix`, `serde`, `serde_json`, `signal-hook`, `thiserror`, `tokio`, `tracing`, `tracing-subscriber` |
| `belay-sqlite` | `belay-core`, `rusqlite`, `thiserror` |
| `belay-git` | `belay-core`, `thiserror` |
| `belay-discovery` | `belay-core`, `serde`, `serde_json`, `thiserror`, `tokio` |
| `belay-skill` | `belay-core`, `clap`, `serde`, `serde_json`, `sha2`, `shlex`, `thiserror` |
| `belay-test` | `belay-core`, `rustix`, `rustix-openpty`, `serde_json`, `tempfile` |

`belay-core` never depends on `clap`, `axum`, `rmcp` or `tokio`, directly or not. `scripts/check-core-deps.sh` enforces this.

## Logic, adapters and lints

A tool, the sample included, keeps its command logic apart from its command line adapter (`examples/sample/src/logic.rs` and `main.rs`).

* Logic takes typed input and returns typed output. It does not import `clap` beyond `ValueEnum`, print, exit, or read standard input, the environment or the working directory. The adapter passes these facts in.
* belay crates read the tool's variables and the agent markers from the `Env` value they are given. `belay-cli` is the adapter that builds it from the process.
* The lint list is `crates/belay-cli/lints/clippy.toml`. Allow a lint only with a written reason: `#[allow(clippy::disallowed_methods, reason = "...")]`.
* `examples/sample/clippy.toml` and `nix/checks/fixture/clippy.toml` track that list. Change all three together, and add a call for each new entry to the table in `scripts/check-lints.sh`.

## Releases

* `release.toml` configures `cargo release`: one version for all crates, one tag `v<version>`, releases from `main` only, nothing published to crates.io and no automatic push. `nix develop -c cargo release patch` is a dry run; it changes nothing without `--execute`.
* `docs/adopting.md` names the latest release tag in its Cargo and flake examples. `cargo release` rewrites those tags through `pre-release-replacements` in `crates/belay-core/Cargo.toml`, on `belay-core` for the same reason as the hook below. A dry run prints the change and does not make it. An example in a new form needs its own pattern there. When a change makes the page's snippets fail against the latest release, say so between `<!-- unreleased -->` and `<!-- end unreleased -->` comments, each block followed by a blank line; the release removes them.
* A version bump also changes the lock files. `cargo release` updates the root `Cargo.lock` only, and while the sample uses path dependencies a bump leaves `examples/sample/Cargo.lock` behind, which fails a `--locked` build of the sample. `scripts/release-sample-lock.sh` refreshes it and stages it as a pre-release hook, declared on `belay-core` rather than in `release.toml` because a workspace-level hook runs once per crate. The hook also runs during a dry run, so it reads `DRY_RUN` and does nothing then.
