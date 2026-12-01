# 1. Adopt a shared library

* **Status:** Accepted

## Context

Two command-line tools, scree (a ticket tracker) and cairn (a review tool), are used by people and by coding agents. They follow a similar design, written twice, and the two copies of the supporting code have drifted. The same exit number can mean different things, errors have different shapes, and the tools disagree about who is calling and which repository a directory belongs to. An agent that has learned one tool can act wrongly in the other. Each shared fix has to be made twice and kept in step by hand, and every further tool would add another copy.

## Decision

The shared parts live in one repository, belay: a library of Rust crates, Nix functions that package a tool and its service, and reusable GitHub workflows. A tool consumes them at a pinned tag, or at a pinned commit for workflows. The tool calls the library and keeps its own logic, schema, interfaces and `main`. A test crate runs the built binary to check the behavior that types and lints cannot.

## Consequences

* A rule such as the exit table or the role choice has one implementation, and a new tool starts with it.
* A tool can skip or misuse a shared part. Lint rules and binary checks catch some of this. Review has to catch the rest.
* Each tool pins a version. A fix reaches a tool only when that tool updates, so tools can differ until each has upgraded on its own.
* A change to belay can require changes in every tool that updates.
* clippy reads its list from the tool, so each tool holds a copy of the lint list. The Nix checks report a copy that lacks an entry, and someone still has to add it.
* Tools that move to belay change behavior that their callers may rely on.

## Alternatives

**A written contract, with each tool fixed to match it.** This is the least work at first and adds no dependency. It leaves two implementations of every rule, and nothing but attention keeps them equal. It gives a new tool nothing to start from.

**A black-box test suite and a project template.** The tests would detect differences, and the template would give a new tool a starting point. Existing tools would still carry separate code, each fix would still be written once per tool, and copies made from a template drift as soon as they are made. belay keeps the idea of binary checks and ships them with the library.

**One repository for the library and the tools.** Changes across the library and its users would be one commit, with no version pinning. It would tie the history, releases and packaging of separate tools together, and a tool could not choose when to take a change.

**One command interface with a registry that runs every command.** Each command would implement a common trait, and every interface would be generated from the registry. It forces commands with different shapes into one signature and makes belay run the tool. belay uses command records instead: they describe each command, and nothing executes through them.
