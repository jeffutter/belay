use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[command(external_subcommand)]
    External(Vec<String>),
    #[command(skip)]
    Skipped,
}

fn main() {}
