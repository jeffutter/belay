# belay

belay is a Rust library for command-line tools that both people and coding agents run. It holds the parts that should behave the same in every such tool: who is calling, how text gets in, how results and errors come out, and what the exit status means. It also generates the agent skill, the instructions file an agent reads to learn a tool. Further crates handle SQLite, git and finding a running server, and Nix functions package a tool and its server.

A tool calls belay. belay does not run the tool: domain logic, database schemas, user interfaces and `main` stay in the tool. belay is written for Linux and macOS and declares Rust 1.89 as its minimum version.

## Crates

| Crate | What it holds |
|---|---|
| `belay-core` | Error categories, the exit table, result status and warnings, caller identity, output format choice, command records, diagnostics and progress reporting |
| `belay-macros` | The `Specs` and `Report` derives, used through `belay-core` |
| `belay-cli` | Parsing, the shared flags, text arguments, output, the runner for commands that wait, a terminal progress bar, and the lint list |
| `belay-sqlite` | The database path, opening, migration and write transactions |
| `belay-git` | Which repository or worktree a directory belongs to |
| `belay-discovery` | How a command finds the running server of a database |
| `belay-skill` | Skill file generation and its check |
| `belay-test` | Checks of a built binary and assertions on command output |

Beside the crates, `nix/` holds the functions that package a tool and its service, and `.github/workflows/` holds reusable workflows for CI, security audit and release.

## The sample tool

`examples/sample` is a small tool, with the binary `sample`, that uses every belay crate. It keeps short named notes.

| Command | What it does |
|---|---|
| `list` | Lists all notes by name |
| `put` | Writes a note, if it is still at the revision you read |
| `seal` | Closes a note to further writes. Only the human role may |
| `wait` | Waits until a note moves past a revision |
| `serve` | Serves the database until interrupted |
| `status` | Shows the address of the running server |
| `skill` | Prints the agent skill, or checks an installed copy |
| `doctor` | Shows how this call is set up |
| `completions` | Prints completions for a shell |
| `schema` | Prints the schema of a result or an input, or lists them |
| `docs` | Prints a longer explanation, or lists the topics |

Try it on a throwaway database:

```sh
nix develop
export SAMPLE_DB="$(mktemp -d)/sample.db"
cargo run --manifest-path examples/sample/Cargo.toml -- put plan 'First the parts.' --base 0
cargo run --manifest-path examples/sample/Cargo.toml -- list
cargo run --manifest-path examples/sample/Cargo.toml -- skill
```

## Build and check

The Nix development shell provides the toolchain and the helper programs.

```sh
nix develop -c cargo build
nix develop -c cargo nextest run
nix flake check
nix flake check ./examples/sample
```

[AGENTS.md](AGENTS.md) lists every check.

## Documents

* [The contract](docs/contract.md): how a tool built on belay behaves.
* [Adopting belay](docs/adopting.md): how to build a tool on it, and how to upgrade one.
* The crate documentation, built with `nix develop -c cargo doc --workspace --no-deps --open`: every public type and function.

## License

[MIT](LICENSE)
