/// Which roles may run a command.
///
/// Closed: any role, or one of the two sides.
///
/// This only describes the rule; the command's own logic enforces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RolesAllowed {
    Any,
    HumanOnly,
    AgentOnly,
}

/// The record that describes one command.
///
/// A record with neither `writes` nor `local` is a read command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    /// The command's names from the top level down, such as `["criteria", "add"]`.
    pub path: Vec<&'static str>,
    /// A later adapter may offer the command over MCP. Off unless stated.
    pub mcp: bool,
    /// Which roles may run the command.
    pub roles: RolesAllowed,
    /// The command uses the caller's directory.
    pub needs_dir: bool,
    /// The command changes the database or the caller's files.
    pub writes: bool,
    /// The generated skill shows the command.
    pub in_skill: bool,
    /// The command runs on the caller's own machine as a process, such as a
    /// server, a terminal interface or skill output. It may also write.
    pub local: bool,
}

/// A command set that can list the record of each of its commands.
pub trait Specs {
    fn specs() -> Vec<CommandSpec>;
}
