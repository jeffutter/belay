# The contract

How a tool built on belay behaves toward its callers. `<PREFIX>` is the tool's environment variable prefix, such as `SAMPLE`, and `<name>` is the tool's name.

belay guarantees a rule only when the tool uses the matching part of belay, as [Adopting belay](adopting.md) describes. The tool's own logic can still break a rule.

A **command record** is what a tool declares about each of its commands: whether it reads, writes or runs as a local process, and which role may run it. The **agent markers** are variables that show an agent is calling (see "Role, author and session").

## Exit statuses

| Status | Error codes | Meaning | What a caller should do |
|---|---|---|---|
| 0 | | Success | Read the result on standard output |
| 1 | `failure` | Unexpected error, or a check that found problems | With an error, report it. With a result and no error, read the findings |
| 2 | `usage` | Malformed command line or request | Fix the command. Run it with `--help` |
| 3 | `not_found` | Missing target or no running server | Check the id, or start the server |
| 4 | `invalid`, `refused` | Content the tool rejected, or an action its rules block | Read the message. Do not retry unchanged |
| 5 | `conflict` | Another writer got there first | Read the current state, merge, then retry. Do not drop the check that failed |
| 6 | `unavailable` | A program the tool needs is missing or cannot run | Install it or enter the dev shell, run `doctor` if the tool has one, then retry |
| 7 | | Timed out, and a result is printed | Run the command again to keep waiting |
| 8 | `storage`, `busy` | Database, schema or file system error | Retry once if the code is `busy`. Otherwise report it |

Status 1 has two cases. A failed command writes an error and no result. A check that ran and found problems writes its result on standard output and no error.

## Errors

An error goes to standard error. In the JSON format it is one line:

```json
{"error":{"code":"conflict","message":"note `plan` is at revision 1, not 0"}}
```

In the text format:

```text
error: note `plan` is at revision 1, not 0
```

The message is the error's text followed by the text of each of its causes, outermost first, joined with `: `. A message can span more than one line, as the messages for a wrong command line do. The text form prints those lines as they are, so an error in text may span several lines. The JSON form escapes each newline.

Each error has a category, which fixes its code, its exit status and the HTTP status for a web adapter:

| Code | Exit | HTTP |
|---|---|---|
| `failure` | 1 | 500 |
| `usage` | 2 | 400 |
| `not_found` | 3 | 404 |
| `invalid` | 4 | 422 |
| `refused` | 4 | 422 |
| `conflict` | 5 | 409 |
| `storage` | 8 | 500 |
| `busy` | 8 | 503 |
| `unavailable` | 6 | 503 |

A command line that does not parse is a `usage` error in the same shape. `--help` and `--version` print to standard output and exit 0. Usage lines, in help and in these errors, list the positional arguments in the order they are typed, including the case where a flag replaces one. A command group called without its subcommand exits 2. In the text format it prints the group's help on standard error. For a call that doesn't specify a command at all, a tool can print its help on standard output and exit 2, as the sample does.

## Results, status and warnings

A result goes to standard output. A command that produced a result ends with one of three statuses:

| Result status | Exit |
|---|---|
| Done | 0 |
| Findings: a check ran and found problems | 1 |
| Timed out: a wait ran out of time | 7 |

* In the JSON format the result is followed by a newline.
* In the text format a newline is added if the text does not end with one. An empty text doesn't write anything.
* A result that supplies raw bytes is written unchanged in both formats.
* Text may be colored only when standard output is a terminal and `NO_COLOR` is unset or empty.

A warning is something the caller should know that did not stop the command. It goes to standard error as `warning: <message>`, one for each warning, in both formats. The warnings of a result are written after the result. Warnings of a call that then fails come before the error, so the error is the last thing on standard error.

## Logging

A command that logs, such as a server, writes one line for each event to standard error, as text in both formats. `<PREFIX>_LOG` sets the level, in `RUST_LOG` syntax (`debug`, or `info,hyper=warn`). Unset, or with a value that does not parse, the level is `info`. A word without `=` must be a level, so a whole target is written `hyper=trace`. Log lines are colored only on a terminal with `NO_COLOR` unset or empty. A command that does not log writes none.

## Progress

A long-running command shows progress through `Cli::progress`, which gives its logic a `Progress`.

* Progress goes to standard error, never standard output, so a result stays parseable.
* It is drawn only when standard error is a terminal, the format of errors is text, and no agent marker is set. In every other case, including the JSON format, `report` does nothing: no periodic lines and no escape sequences.
* A bar that is shown is drawn again several times a second, so the spinner moves and the latest report stays on screen while the command makes no new one.
* The display is never colored, so `NO_COLOR` changes nothing.
* The bar is lifted off the screen for each log line, warning and result, and removed before `finish` writes the result. Warnings still follow the result, and the error is still the last thing on standard error.
* On SIGINT in or after `run_async` the bar is cleared before the process ends by the signal, as "Signals" says. The cursor is never hidden.

When a reader closes a pipe, writing to that stream stops and nothing else changes: the exit status stays. Any other failure to write the result or a warning is a `storage` error with status 8, whatever status the result had. A result that cannot be serialized is a `failure` with status 1.

## Role, author and session

Identity needs a declared human role, such as `human`. Without it the tool has no `--role`, `--author` or `--session`, and it reads none of the matching variables.

Roles guard against mistakes. They are not a security boundary: any caller can pass `--role`.

**Role** is the first of:

1. `--role`, either `agent` or the tool's name for the human side
2. `<PREFIX>_ROLE`, with the same two values
3. `agent`, if an agent marker is set: `CLAUDECODE`, `AI_AGENT`, `CLAUDE_CODE_ENTRYPOINT` or `PI_CODING_AGENT`, whatever its value
4. the human side, if standard input and standard output are both terminals
5. `agent`

A `<PREFIX>_ROLE` with any other value is a `usage` error, even when `--role` is given.

A command that always runs as one role, such as a server that only humans use, takes that role whatever the list says, and records the reason as `forced`.

**Author** is the first of `--author`, `<PREFIX>_AUTHOR` and the name of the role.

**Session** is the first of `--session`, `<PREFIX>_SESSION` and `CLAUDE_CODE_SESSION_ID`. It may be absent. belay records whether the session was named for this tool, by the flag or by the tool's variable.

An empty `--author` or `--session` counts as absent. A variable that is set but empty counts as unset, markers included. A `<PREFIX>_AUTHOR` or `<PREFIX>_SESSION` that is not valid UTF-8 is a `usage` error, even when the flag is given.

A command's record says whether it is limited to one role. The tool's logic enforces the limit.

## Output format

The format is `json` or `text`, the first of:

1. `--json` or `--text`. Giving both is a `usage` error
2. `<PREFIX>_FORMAT`, `json` or `text`. Any other value is a `usage` error. It is not read when a flag is given
3. `json`, if an agent marker is set
4. `text`, if the stream is a terminal
5. `json`

The role plays no part. The stream in step 4 is standard output for results and standard error for errors, so the two can differ. When the command line does not parse, or the format or identity cannot be worked out, the error follows the same order using standard error, and falls back to JSON if the format itself cannot be decided. `--json` and `--text` then count where they stand as flags, not as the value of one, as in `--<field> --text`. On a command line that does not parse, this is a best effort.

## Shared flags

`--db <DB>`, `--json` and `--text`, and in a tool with identity `--role`, `--author` and `--session`, are accepted at every command level. A value typed on the command line is used instead of the environment variable. belay reads the `<PREFIX>_` variables itself, not `clap`, and an empty one counts as unset.

The same rule covers a variable a tool gives to one of its own flags. The command line is checked first, and the variable is read only when no flag was given. An empty value counts as unset. A value that cannot be used is a `usage` error whose message carries the variable.

## Text input

A long text argument takes its value from the command line, from a file or from standard input. Which of these a command offers depends on the argument:

| Argument | Forms |
|---|---|
| Optional text | `--<field>` or `--<field>-file` |
| Required text | positional or `--<field>-file` |
| Optional positional text | positional or `--<field>-file` |
| Repeated text | `--<field>` and `--<field>-file`, each any number of times, kept in command line order |
| Title | positional, or `--<field>`. No file flag |

* The value `-`, inline or as the path of a file flag, reads standard input.
* A positional text that looks like a long flag, `--word` or `--word=...`, is a `usage` error unless it follows `--`, so that a mistyped flag is not stored as the text. Every flag then comes before the `--`. Other text that starts with a hyphen, such as `- item`, `-x`, `-` or `---`, needs no `--`, and neither does the value of a flag, as in `--<field> --word`.
* Standard input can be read once in a call. A second argument that asks for it is a `usage` error.
* Reading standard input from a terminal is refused with a `usage` error.
* From standard input or a file, one final newline (`\n` or `\r\n`) comes off the end. The rest of the text arrives unchanged.
* Empty input from standard input or a file, after that removal, is a `usage` error. An empty inline value is passed to the tool as it is.
* Each text has a size limit in bytes, set by the tool. A longer text is `invalid`.
* Text from standard input or a file that is not UTF-8 is `invalid`.
* A file that cannot be read is a `usage` error whose message carries the path.
* An empty path, as in `--<field>-file ''`, is a `usage` error.

A command that takes content as raw bytes has a required `PATH` argument. `-` reads standard input unchanged. The bytes may be empty, up to the tool's limit. Reading from a terminal is refused, as is a second read in the same call. Any other path is handed to the tool unchecked. An empty path is a `usage` error, as it is for `--db`. A command can see whether the caller gave `-` before it reads, so it can refuse a misuse without draining the stream.

## Signals

This applies to a command that waits and runs through the runner, `run_async` in `belay-cli`.

* While the command runs, SIGINT cancels it, and the process then ends by that signal. It does not print a result, also when the signal arrives as the command finishes. What the command printed while it ran stays printed.
* The command sees the signal when it next waits. Ending it can also be delayed by blocking work that is still running, such as a read of standard input.
* A second SIGINT ends the process by that signal at once, in all of these cases.
* Once the command's work has finished without an interrupt, the first SIGINT ends the process by that signal. This includes the time the runner waits for remaining blocking work and the time the result is written.
* The progress bar is removed before the first SIGINT ends the process. A second one that does not wait for the first may leave it on screen, and so may a signal to a command that does not use the runner.
* With several runners on threads of one process, SIGINT cancels each command that is running, and the process ends when each has been cancelled.
* A command does not react to SIGTERM, which keeps its default action unless a server in the same process holds it.

A server does not use the runner. It builds its own runtime and decides what its signals do. `belay_cli::shutdown_signal()` is the usual choice: it completes on SIGINT or SIGTERM, and a server that ends then removes its discovery socket and exits 0. The sample's `serve` does this. A second SIGINT or SIGTERM, during a shutdown that is slow or stuck, ends the process by that signal at once, and the socket may remain. A server that drops the future before it completes gives both signals back their default action.

A server may run a command through the runner in its own process. While the server holds its shutdown future, the signals are the server's: the first completes the future and cancels no command, so the shutdown runs to its end. The server has to end a command that does not finish by itself, and a second signal ends the process at once.

## Database

### Path

The database path is the first of:

1. `--db`
2. `<PREFIX>_DB`
3. `$XDG_DATA_HOME/<name>/<name>.db`
4. `$HOME/.local/share/<name>/<name>.db`

"Config file and cache directory" below gives the rules for empty, relative and missing values, which hold for this path too. A result that shows a path that is not UTF-8 replaces those bytes with U+FFFD, so the shown path cannot be passed back.

### Opening for writing

* The directory and the database are created if needed. Where the path is a symlink, they are those of its target.
* A database with a schema newer than the program supports is refused with a `storage` error before anything is written.
* The connection waits 5 seconds for a locked database, then fails with `busy`. It uses WAL mode and enforces foreign keys. Where SQLite cannot use WAL, such as through a VFS without shared memory, the open still succeeds in the old journal mode: readers and writers then block each other, and every open takes the migration lock described below.
* A symlink to the database file is followed, so every path to one database shares its lock. Hard links to a database are not supported.
* An upgrade, and the switch of a database that is not yet in WAL mode, holds an exclusive lock on `<db>.migrate.lock`, `<db>` being the file after links. A process that has an upgrade to run waits up to 30 seconds for it, then fails with `busy`. A process whose database is current and only has to switch fails with `busy` after about 5 seconds in all, whether it waits for the lock or for another program that is using the database. The lock file stays afterwards. A database that is current and in WAL mode is opened without the lock.
* The steps that have not run yet execute in one transaction. Foreign keys are checked after the last step. If a step fails or a row breaks a foreign key, nothing is upgraded. A failing step is named by its number in the error. A step with a `BEGIN`, `COMMIT`, `END` or `ROLLBACK` statement fails in the same way, so no step can keep a part of the upgrade. Savepoints, `ROLLBACK TO` among them, and the `BEGIN ... END` of a trigger are allowed. For rows that already break a foreign key, the error gives their number, lists up to the first 10 and says how to see them all. When only the upgrade would break rows, the error says that a migration step is at fault.
* A write runs in a transaction that takes the write lock before its first statement.

### Opening for reading

A read-only open doesn't change the database. It won't create a missing one or migrate an existing one. Older schemas open as they are, and newer ones are refused. SQLite may still create the `-wal` and `-shm` files beside it, so the directory of the database must be writable unless another connection has made them already; otherwise the error is `storage` and says so. A tool's diagnostics use read-only access and report a database as missing, behind or newer than supported.

## Config file and cache directory

The config file path is the first of:

1. `--config`, only in a tool that defines it
2. `<PREFIX>_CONFIG`
3. `$XDG_CONFIG_HOME/<name>/config.toml`
4. `$HOME/.config/<name>/config.toml`

The cache directory is the first of:

1. `<PREFIX>_CACHE`
2. `$XDG_CACHE_HOME/<name>`
3. `$HOME/.cache/<name>`

belay does not add a shared `--config` flag, which would reserve the name in every tool. The cache directory has no flag. These rules hold for both, and for the database path:

* An empty variable counts as unset. So does an empty flag value that a tool passes to `config_path` or `resolve_path`, but a flag that takes a path refuses an empty one as a `usage` error before that, as `--db ''` does.
* A relative path in `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `XDG_DATA_HOME` or `HOME` is ignored, as the XDG Base Directory specification says, and the next source applies. A path from a flag or a `<PREFIX>_` variable is used as given, relative or not, and may hold bytes that are not UTF-8.
* If no source applies, the error is `storage`. The resolvers only compute a path; nothing is created or read.

`Diagnostics` shows the two as `config` and `cache`, so those are reserved keys.

## Git scope

belay asks the `git` program, version 2.31 or later, which repository a directory belongs to. The answer is one of:

* **none**
* **checkout**, with the root of the checkout
* **worktree**, with the root of the repository's main checkout and the path of this linked worktree

Paths are canonical. A submodule is its own project, so inside it the scope is the submodule.

The scope is **none** outside a repository, inside a git directory, in a bare repository, and in a linked worktree whose main checkout git does not record: the git directory is not named `.git` and `core.worktree` is not set.

For a linked worktree, `core.worktree` of the shared git directory names the root when it is set. Otherwise, a shared git directory named `.git` makes its parent directory the root. This also means:

* A linked worktree of a bare repository whose directory is named `.git` is a **worktree** whose root is the parent of that directory, although nothing is checked out there. The bare directory and its parent are themselves **none**.
* When `core.worktree` names no directory, whether the path is relative or absolute, asking from the main checkout of that repository or from its git directory is an `unavailable` error. A linked worktree treats the setting as unset: its root is the parent of a git directory named `.git`, and otherwise the scope is **none**.

A directory that does not exist is **none**, so a caller may pass a project root that has been removed.

The answer is an `unavailable` error when git is not installed, and when git fails for any reason other than being outside a repository, such as a `safe.directory` refusal or a linked worktree whose repository is gone. The message holds what git wrote. It is a `storage` error when:

* the directory cannot be looked up, because a parent directory cannot be searched;
* the directory is removed after the check, or cannot be entered for lack of execute permission;
* git reports a path that cannot be resolved or that contains a newline.

The directory decides which repository is meant: git is run without the inherited variables that choose a repository, an index or an object store (`GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE` and their kin), which git sets for its hooks. The `belay-git` documentation lists them. Settings passed with `git -c` still apply.

## Server discovery

A running server listens on the Unix socket `<file>.sock`, which both sides derive from the database path. `<file>` is that path with symbolic links to the database followed, so a link and its target have one server.

**Ownership.** A server holds an exclusive lock on `<file>.sock.lock` for as long as it serves, so one database has at most one server. The system releases the lock when the process ends for any reason. The holder of the lock replaces a socket left at the path; anything there that is not a socket is left alone, and the server fails to start. The socket's mode is set to `0600` once it is bound. A server that stops normally removes the socket. The lock file is never removed. The directory of the database must exist.

A second server for the same database fails with a `failure` error. A socket that cannot be set up, such as when its path is too long for the system, is a `storage` error.

**Protocol.** On one connection the client writes one request line and the server writes one reply line.

* The only request is `status`. The reply is one flat JSON object: `version`, `pid` and the tool's own fields.
* Any other request is answered with `{"error":"unknown request"}`.
* The server reads at most 64 bytes of a request. A reply is at most 4096 bytes, not counting its newline.
* Each side gives an exchange 2 seconds. For the client that includes connecting.

**What a command concludes.** No server is running when there is no socket, when its path is too long to have been bound, or when nothing listens on it and no server holds the lock. A server that holds the lock and refuses or does not take a connection, as one that has stopped accepting does, is a `storage` error. A command that is refused like this, or whose connection closes without an answer, as by a server that is stopping, tries once more within the same 2 seconds, and then reports a `storage` error. So is any other failure to connect, a failed or late exchange, and a reply that is too long or is not a status.

## Skill file

The skill file tells an agent how to use the tool. The tool prints it, and can compare an installed copy with it.

```text
---
name: <name>
description: <one line>
<name>_version: <version>
hash: <SHA-256 of the body, in hexadecimal>
---

<body>
```

The file ends with one newline and is printed unchanged in both formats.

The body is the tool's template with each `{{slot}}` replaced. The template must use every slot, including the built-in `reference` and `input`. `input` shows how to pass long text through a here document. The reference says that an agent gets JSON and how to ask for text, then holds the global flags, then a section for each command that the tool's records put in the skill (usage line, description, the role if only one may run it, and arguments), then the exit table. A tool may replace the advice for a status.

A usage line is written so that a call typed after it from left to right parses: `[OPTIONS]`, the required flags and the required choices between flags, then the positionals, with a flag that can stand in for one in its place and `--` before one that needs it. A required flag that takes as many values as follow it comes after the positionals, but ahead of the `--` where the line has one.

A check compares a file byte for byte and prints the path with its state:

| State | Exit |
|---|---|
| `current` | 0 |
| `different` | 1 |
| `missing` | 1 |

A file that exists and cannot be read is a `storage` error. Parts that do not fit together, such as an unused slot, a slot given twice or a command without a record, are a `failure`. A replaced advice stays in its table cell: a `|` is escaped and a line break becomes a space.

Known limits:

* The reference lists global flags from the root command only. A global argument declared below the root appears nowhere.
* The test helper that parses the commands shown in the prose is not a shell. It does not check a command inside `$(...)` or backticks or one run by another program such as `xargs`, nor a value only the shell or the reader knows, such as `"$ID"` or `<ID>`. Its documentation, `belay_skill::testing::assert_prose_parses`, says what it reads.
* The description is written into the header without quoting, so the tool must choose text that is valid there.

## Completions

A tool prints its shell completions with `completions <shell>`, where `<shell>` is `bash`, `zsh`, `fish`, `elvish` or `powershell`. It is a `local` command that is `hidden_from_skill`. The script is written to standard output unchanged in both formats, so it can be redirected into a file or passed to `source`. It completes the tool's own commands and flags and needs no database or directory. An unknown shell is a parse error, exit 2.

## Schemas and docs

A tool whose contracts are too large or too precise for its skill (the shape of an input file, the JSON a command prints, the rules of an authoring format) offers `schema [NAME]` and `docs [TOPIC]`. They are `local` commands that the skill lists, so an agent reads them instead of guessing. They need no database or directory.

* With a name, `schema` prints that schema and `docs` prints that topic's prose.
* A schema is JSON, printed pretty, or text, such as a TypeScript declaration file or a grammar.
* A schema of either kind, and a topic, is written the same in both formats, with a final newline added if it has none. `--json` does not wrap or quote a text schema, so it can be redirected into a file such as `scene.d.ts`.
* With no name, each prints an index. In the JSON format it is an array of `{name, summary}`. In the text format it is one line each: the name, padded with spaces to the longest name, two more spaces and the summary.
* A name that is not registered is a `usage` error, exit 2, whose message lists the valid names.
