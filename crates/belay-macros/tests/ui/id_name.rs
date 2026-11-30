use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[belay(reads)]
    #[command(id = "display")]
    Show,
}

fn main() {}
