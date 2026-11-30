use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    Unit,
    /// An optional subcommand lets the command run bare, so it needs a record.
    Optional {
        #[command(subcommand)]
        command: Option<Child>,
    },
    #[belay(mcp)]
    NoAccess,
    #[belay]
    Bare,
}

#[derive(Subcommand, belay_core::Specs)]
enum Child {
    #[belay(reads)]
    Status,
}

fn main() {}
