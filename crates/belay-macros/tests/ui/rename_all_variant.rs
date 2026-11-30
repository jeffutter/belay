use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[belay(reads)]
    #[command(rename_all = "snake_case")]
    ShowAll { long_flag: bool },
}

fn main() {}
