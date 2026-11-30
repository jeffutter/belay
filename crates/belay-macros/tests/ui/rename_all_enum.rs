use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
#[command(rename_all = "snake_case")]
enum Command {
    #[belay(reads)]
    ShowAll,
}

fn main() {}
