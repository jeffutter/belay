/// The fixed facts about a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolInfo {
    pub name: &'static str,
    /// The prefix of the tool's environment variables.
    pub env_prefix: &'static str,
    /// The tool's own name for the human side, if it has one.
    pub human_role: Option<&'static str>,
    pub version: &'static str,
}

/// Which side is acting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Agent,
    Human,
}

/// The identity a caller stated explicitly. `None` means the caller did not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdentityFlags {
    pub role: Option<Role>,
    pub author: Option<String>,
    pub session: Option<String>,
}
