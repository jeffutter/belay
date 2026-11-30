//! `clap` applies these to the command that holds the enum.

use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
#[command(alias = "crit", visible_alias = "c")]
enum Criteria {
    #[belay(writes)]
    Add,
}

#[derive(Subcommand, belay_core::Specs)]
#[command(aliases = ["note"])]
#[command(alias("remark"))]
enum Comment {
    #[belay(writes)]
    Add,
}

// No `Specs` here: the rejected enums have no impl to collect.
#[derive(Subcommand)]
enum Command {
    #[command(subcommand)]
    Criteria(Criteria),
    Comment {
        #[command(subcommand)]
        action: Comment,
    },
}

fn main() {}
