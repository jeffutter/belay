use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[command(flatten)]
    Shared(Child),
}

#[derive(Subcommand, belay_core::Specs)]
enum Child {
    #[belay(reads)]
    Status,
}

fn main() {}
