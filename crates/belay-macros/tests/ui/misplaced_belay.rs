use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
#[belay(reads)]
enum Command {
    #[belay(reads)]
    Named {
        #[belay(mcp)]
        id: String,
    },
}

fn main() {}
