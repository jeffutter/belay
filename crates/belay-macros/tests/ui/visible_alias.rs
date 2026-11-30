use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[belay(reads)]
    #[command(visible_alias = "s")]
    Show,
    #[belay(reads)]
    #[command(visible_aliases = ["l", "ls"])]
    List,
    #[belay(reads)]
    #[command(short_flag = 'R', visible_short_flag_alias = 'r')]
    Remove,
    #[belay(reads)]
    #[command(long_flag = "sync", visible_long_flag_alias = "synchronize")]
    Sync,
}

fn main() {}
