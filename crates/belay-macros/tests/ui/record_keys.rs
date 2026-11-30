use clap::Subcommand;

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[belay(reads, writes)]
    TwoAccess,
    #[belay(reads, local, writes)]
    ThreeAccess,
    #[belay(reads, human_only, agent_only)]
    BothRoles,
    #[belay(read)]
    Unknown,
    #[belay(reads, reads)]
    Repeated,
    #[belay(reads, mcp = true)]
    Value,
    #[belay(reads, mcp(true))]
    Call,
    #[belay(reads)]
    #[belay(mcp)]
    TwoAttributes,
}

fn main() {}
