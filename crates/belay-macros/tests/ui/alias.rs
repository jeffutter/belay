use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[belay(reads)]
    #[command(alias = "s")]
    Show,
    #[belay(reads)]
    #[command(aliases = ["l", "ls"])]
    List,
    #[belay(reads)]
    #[command(alias("g"))]
    Get,
    #[belay(reads)]
    #[command(short_flag = 'R', short_flag_alias = 'r')]
    Remove,
    #[belay(reads)]
    #[command(long_flag = "sync", long_flag_alias = "synchronize")]
    Sync,
}

fn main() {}
