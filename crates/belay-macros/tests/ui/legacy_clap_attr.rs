use clap::{Parser, Subcommand};

// `Parser` rather than `Subcommand`, because it also declares `structopt`.
#[derive(Parser, belay_core::Specs)]
#[clap(rename_all = "snake_case")]
enum Command {
    #[belay(reads)]
    #[clap(name = "display")]
    Show,
    Comment {
        #[clap(subcommand)]
        action: Child,
    },
    #[structopt(flatten)]
    Shared(Child),
}

#[derive(Subcommand, belay_core::Specs)]
enum Child {
    #[belay(reads)]
    Status,
}

fn main() {}
