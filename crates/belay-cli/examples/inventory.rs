//! Prints the help of an inventory tree: `inventory <tool> [ARGS...]` runs the
//! tool's command with ARGS and `--help`.

use std::env;
use std::process::ExitCode;

use belay_cli::usage_in_typed_order;
use clap::error::ErrorKind;

#[path = "../tests/inventory/cairn.rs"]
mod cairn;
#[path = "../tests/inventory/scree.rs"]
mod scree;

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let command = match args.next() {
        Some(tool) if tool == "scree" => scree::command(),
        Some(tool) if tool == "cairn" => cairn::command(),
        _ => {
            eprintln!("usage: inventory <tool> [ARGS...], where <tool> is scree or cairn");
            return ExitCode::from(2);
        }
    };
    let name = command.get_name().to_owned();
    let mut line: Vec<_> = std::iter::once(name.into()).chain(args).collect();
    if !line.iter().any(|arg| arg == "--help" || arg == "-h") {
        // Before any `--`, after which it would be a value.
        let end = line.iter().position(|arg| arg == "--");
        line.insert(end.unwrap_or(line.len()), "--help".into());
    }
    match usage_in_typed_order(command).try_get_matches_from(line) {
        Err(error) if error.kind() == ErrorKind::DisplayHelp => {
            print!("{}", error.render());
            ExitCode::SUCCESS
        }
        // Only help succeeds: anything else means ARGS do not name a command.
        Err(error) => {
            eprint!("{}", error.render());
            ExitCode::from(2)
        }
        Ok(_) => {
            eprintln!("these arguments do not ask for help");
            ExitCode::from(2)
        }
    }
}
