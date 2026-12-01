//! A test tool with identity.

mod shared;

use std::process::ExitCode;

use belay_cli::{Globals, Parsed, clear_empty_vars};
use belay_core::ToolInfo;
use clap::Parser;

belay_cli::global_args!("BELAYTT", human = "human");

const TOOL: ToolInfo = ToolInfo {
    name: "belaytt",
    env_prefix: "BELAYTT",
    human_role: Some("human"),
    version: env!("CARGO_PKG_VERSION"),
};

#[derive(Parser)]
#[command(name = "belaytt", version)]
struct Root {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    command: Option<shared::Command>,
}

impl Parsed for Root {
    fn globals(&self) -> Globals {
        self.global.values()
    }
}

fn main() -> ExitCode {
    // SAFETY: first in `main`, so no other thread exists.
    unsafe { clear_empty_vars(TOOL.env_prefix) };
    shared::run(&TOOL, |root: Root| root.command)
}
