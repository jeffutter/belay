use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[belay(reads)]
    Web {
        #[command(subcommand)]
        command: Child,
        #[arg(long)]
        port: Option<u16>,
    },
}

#[derive(Subcommand, belay_core::Specs)]
enum Child {
    #[belay(reads)]
    Status,
}

fn main() {}
