use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
};

use serde::Serialize;

use crate::ResolveError;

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
///
/// Closed: the two sides are fixed by the contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Agent,
    Human,
}

impl Role {
    /// The name `tool` uses for this side. A tool with no name for the human
    /// side gets `human`.
    pub fn label(self, tool: &ToolInfo) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Human => tool.human_role.unwrap_or("human"),
        }
    }
}

/// The identity a caller stated explicitly. `None` means the caller did not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdentityFlags {
    pub role: Option<Role>,
    pub author: Option<String>,
    pub session: Option<String>,
}

/// The environment variables whose presence shows that an agent is calling.
pub const AGENT_MARKERS: [&str; 4] = [
    "CLAUDECODE",
    "AI_AGENT",
    "CLAUDE_CODE_ENTRYPOINT",
    "PI_CODING_AGENT",
];

/// What a call can see of its process: the environment variables and which
/// standard streams are terminals. A variable that is set but empty reads as
/// unset.
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub vars: HashMap<String, OsString>,
    pub stdin_tty: bool,
    pub stdout_tty: bool,
    pub stderr_tty: bool,
}

impl Env {
    /// The text of a variable. A value that is not UTF-8 reads as unset.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.get_os(name)?.to_str()
    }

    /// The value of a variable as the system holds it. Use this for paths.
    pub fn get_os(&self, name: &str) -> Option<&OsStr> {
        self.vars
            .get(name)
            .map(OsString::as_os_str)
            .filter(|value| !value.is_empty())
    }

    /// Whether `NO_COLOR` asks for no colour, which a value that is set but
    /// empty does not.
    pub fn no_color(&self) -> bool {
        self.get_os("NO_COLOR").is_some()
    }

    /// The first of [`AGENT_MARKERS`] that is set, whatever its value.
    pub fn marker(&self) -> Option<&'static str> {
        AGENT_MARKERS
            .into_iter()
            .find(|name| self.get_os(name).is_some())
    }
}

/// Why [`resolve`] chose a [`Role`].
///
/// Matching on one needs a wildcard arm, because reasons may be added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RoleReason {
    /// The caller stated it.
    Flag,
    /// The tool's role variable.
    Variable,
    /// The named agent marker is set.
    Marker(&'static str),
    Terminal,
    /// Nothing pointed either way.
    Default,
    /// The command always runs as this role, whatever the caller said.
    /// [`resolve`] never gives it.
    Forced,
}

/// Who is acting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Caller {
    pub role: Role,
    /// The tool's name for the role.
    pub role_label: &'static str,
    pub role_reason: RoleReason,
    pub author: String,
    pub session: Option<String>,
    /// Whether the session was named for this tool, by a flag or by the tool's
    /// session variable.
    pub session_explicit: bool,
}

/// Works out who is calling `tool`. A tool with no human role has no callers to
/// tell apart, so the answer is `None` and nothing is read.
///
/// The role comes from the first of: the flag, `<PREFIX>_ROLE`, an agent marker
/// (agent), terminals on both standard input and output (human). Otherwise it
/// is agent. The author is the flag, else `<PREFIX>_AUTHOR`, else the role
/// label. The session is the flag, else `<PREFIX>_SESSION`, else, with
/// `claude_fallback`, `CLAUDE_CODE_SESSION_ID`. An empty flag counts as absent.
pub fn resolve(
    tool: &ToolInfo,
    flags: &IdentityFlags,
    env: &Env,
    claude_fallback: bool,
) -> Result<Option<Caller>, ResolveError> {
    let Some(human) = tool.human_role else {
        return Ok(None);
    };
    let variable = |suffix: &str| format!("{}_{suffix}", tool.env_prefix);
    // A value the caller stated for this tool: the flag, else the variable.
    let stated = |flag: &Option<String>, suffix: &str| {
        flag.as_deref()
            .filter(|value| !value.is_empty())
            .or_else(|| env.get(&variable(suffix)))
            .map(str::to_owned)
    };

    let (role, role_reason) = if let Some(role) = flags.role {
        (role, RoleReason::Flag)
    } else if let Some(value) = env.get(&variable("ROLE")) {
        let role = if value == "agent" {
            Role::Agent
        } else if value == human {
            Role::Human
        } else {
            return Err(ResolveError::BadValue {
                variable: variable("ROLE"),
                value: value.to_owned(),
                expected: format!("agent or {human}"),
            });
        };
        (role, RoleReason::Variable)
    } else if let Some(marker) = env.marker() {
        (Role::Agent, RoleReason::Marker(marker))
    } else if env.stdin_tty && env.stdout_tty {
        (Role::Human, RoleReason::Terminal)
    } else {
        (Role::Agent, RoleReason::Default)
    };

    let role_label = role.label(tool);
    let author = stated(&flags.author, "AUTHOR").unwrap_or_else(|| role_label.to_owned());
    let explicit = stated(&flags.session, "SESSION");
    let session_explicit = explicit.is_some();
    let session = explicit.or_else(|| {
        env.get("CLAUDE_CODE_SESSION_ID")
            .filter(|_| claude_fallback)
            .map(str::to_owned)
    });

    Ok(Some(Caller {
        role,
        role_label,
        role_reason,
        author,
        session,
        session_explicit,
    }))
}
