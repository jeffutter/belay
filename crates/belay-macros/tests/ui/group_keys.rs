use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[belay(reads)]
    #[command(subcommand)]
    OnVariant(Child),
    #[belay(hidden_from_skill, mcp)]
    OnField {
        #[command(subcommand)]
        action: Child,
    },
    #[belay()]
    #[command(subcommand)]
    Empty(Child),
}

#[derive(Subcommand, belay_core::Specs)]
enum Child {
    #[belay(reads)]
    Status,
}

fn main() {}
