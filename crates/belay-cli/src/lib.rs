//! Command-line support for belay: the process adapter of a tool.
//!
//! A tool's `main` does these, in this order:
//!
//! 1. `unsafe { clear_empty_vars(TOOL.env_prefix) }`, as its first statement.
//! 2. [`Cli::parse`] with [`args_from_process`] and [`env_from_process`]. On
//!    `Err`, return that status.
//! 3. Run the command, inside [`run_async`] if it waits.
//! 4. Return [`Cli::finish`] of its result.

mod global;
mod output;
mod parse;
mod run_async;
mod text;
mod usage;

pub use global::{GlobalFlags, Globals, SharedArgs};
pub use output::log_line;
pub use parse::{Cli, Parsed, args_from_process, clear_empty_vars, env_from_process};
pub use run_async::{CliError, run_async};
pub use text::{
    ByteSource, Input, MIB, OptionalPositionalText, PositionalText, RepeatedText, Source, TextArg,
    TextError, TextName, TitleFlag, TitlePositional,
};
pub use usage::usage_in_typed_order;
