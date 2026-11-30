use clap::Subcommand;

const NAME: &str = "show";

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[belay(reads)]
    #[command(name = NAME)]
    Show,
    #[belay(reads)]
    #[command(name("list"))]
    List,
    #[belay(reads)]
    #[command(name = "get", name = "fetch")]
    Get,
}

fn main() {}
