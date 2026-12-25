//! Command-line support for belay: the process adapter of a tool.
//!
//! A tool's `main` does these, in this order:
//!
//! 1. [`Cli::parse`] with [`args_from_process`] and [`env_from_process`]. On
//!    `Err`, return that status.
//! 2. Run the command, inside [`run_async`] if it waits. A long command gets
//!    its [`belay_core::Progress`] from [`Cli::progress`].
//! 3. Return [`Cli::finish`] of its result.
//!
//! A server uses [`shutdown_signal`] instead of `run_async`. A command that
//! writes files for the caller, as `get --out` does, uses [`write_tree`].
//! A tool whose contracts are too large for its skill registers them in a
//! [`Contract`] and answers `schema` and `docs` from it.

mod completions;
mod contract;
mod flag;
mod global;
mod logging;
mod output;
mod parse;
mod progress;
mod run_async;
mod shutdown;
mod signals;
mod text;
mod tree;
mod usage;

pub use clap_complete::Shell;
pub use completions::Completions;
pub use contract::{Contract, ContractError, ContractReply, IndexEntry};
pub use flag::{EnvFlag, FlagCause, FlagError, stated, stated_with, variable};
pub use global::{GlobalFlags, Globals, SharedArgs};
pub use parse::{Cli, Parsed, args_from_process, env_from_process};
pub use progress::CliProgress;
pub use run_async::{CliError, run_async};
pub use shutdown::shutdown_signal;
pub use text::{
    ByteSource, Input, MIB, OptionalPositionalText, PositionalText, RepeatedText, Source,
    SourceHelp, TextArg, TextCause, TextError, TextName, TitleFlag, TitlePositional,
};
pub use tree::{TreeError, TreeFile, write_tree};
pub use usage::usage_in_typed_order;
