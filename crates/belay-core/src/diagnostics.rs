use std::collections::BTreeMap;

use serde::Serialize;

use crate::{Format, FormatReason, Render, Report, RoleReason, Status, Style, Warning};

/// What a tool found out about its own setup. A part that is `None` is left out
/// of both formats.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Diagnostics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<RoleReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<FormatReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<DatabaseReport>,
    /// Where the config file is, from [`crate::config_path`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<PathReport>,
    /// Where the cache directory is, from [`crate::cache_dir`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache: Option<PathReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<ScopeReport>,
    /// `None` for a tool that has no server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerReport>,
    /// Problems the tool found with its setup; any makes the status
    /// `Findings`. The tool pushes each one itself: a database or server part
    /// that reports a problem does not count here by itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
    /// The tool's own facts, written beside the parts above. The keys `role`,
    /// `format`, `database`, `config`, `cache`, `scope`, `server` and `problems` are reserved for
    /// those parts.
    #[serde(flatten)]
    pub tool_fields: BTreeMap<String, serde_json::Value>,
}

/// The caller's role and why it was chosen.
#[derive(Debug, Clone, Serialize)]
pub struct RoleReport {
    pub role: &'static str,
    pub reason: RoleReason,
}

/// The output format and why it was chosen.
#[derive(Debug, Clone, Serialize)]
pub struct FormatReport {
    pub format: Format,
    pub reason: FormatReason,
}

/// The state of the tool's database.
#[derive(Debug, Clone, Serialize)]
pub struct DatabaseReport {
    pub path: String,
    /// The schema version of the database, when it could be read.
    pub schema_version: Option<u32>,
    /// The schema version the tool supports.
    pub supported: u32,
    pub problem: Option<String>,
}

/// A path the tool resolved. It is a string, with characters that are not
/// UTF-8 replaced.
#[derive(Debug, Clone, Serialize)]
pub struct PathReport {
    pub path: String,
}

impl PathReport {
    pub fn new(path: &std::path::Path) -> Self {
        Self {
            path: path.to_string_lossy().into_owned(),
        }
    }
}

/// The part of the file system a call is scoped to.
#[derive(Debug, Clone, Serialize)]
pub struct ScopeReport {
    /// `none`, `checkout` or `worktree`.
    pub kind: &'static str,
    pub root: Option<String>,
    pub worktree: Option<String>,
}

/// The state of the tool's server.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ServerReport {
    NotRunning,
    Running {
        address: String,
        version: Option<String>,
        pid: Option<u32>,
    },
    Unreachable {
        problem: String,
    },
}

impl Report for Diagnostics {
    fn status(&self) -> Status {
        if self.problems.is_empty() {
            Status::Done
        } else {
            Status::Findings
        }
    }

    fn warnings(&self) -> &[Warning] {
        &[]
    }
}

impl Render for Diagnostics {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    /// One line for each present part, then one for each tool field, then one
    /// `problem:` line for each problem, with no newline at the end.
    fn text(&self, _style: &Style) -> String {
        let role = self.role.as_ref().map(|report| {
            let reason = role_reason_name(report.reason);
            format!("role: {} ({reason})", report.role)
        });
        let format = self.format.as_ref().map(|report| {
            let name = match report.format {
                Format::Json => "json",
                Format::Text => "text",
            };
            let reason = format_reason_name(report.reason);
            format!("format: {name} ({reason})")
        });
        let database = self.database.as_ref().map(database_line);
        let config = self
            .config
            .as_ref()
            .map(|report| format!("config: {}", report.path));
        let cache = self
            .cache
            .as_ref()
            .map(|report| format!("cache: {}", report.path));
        let scope = self.scope.as_ref().map(scope_line);
        let server = self.server.as_ref().map(server_line);
        let tool_fields = self
            .tool_fields
            .iter()
            .map(|(key, value)| format!("{key}: {value}"));
        let problems = self
            .problems
            .iter()
            .map(|problem| format!("problem: {problem}"));
        [role, format, database, config, cache, scope, server]
            .into_iter()
            .flatten()
            .chain(tool_fields)
            .chain(problems)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn role_reason_name(reason: RoleReason) -> String {
    match reason {
        RoleReason::Flag => "flag".to_owned(),
        RoleReason::Variable => "variable".to_owned(),
        RoleReason::Marker(name) => format!("marker {name}"),
        RoleReason::Terminal => "terminal".to_owned(),
        RoleReason::Default => "default".to_owned(),
        RoleReason::Forced => "forced".to_owned(),
    }
}

fn format_reason_name(reason: FormatReason) -> String {
    match reason {
        FormatReason::Flag => "flag".to_owned(),
        FormatReason::Variable => "variable".to_owned(),
        FormatReason::Marker(name) => format!("marker {name}"),
        FormatReason::Terminal => "terminal".to_owned(),
        FormatReason::NotTerminal => "not_terminal".to_owned(),
    }
}

fn database_line(report: &DatabaseReport) -> String {
    let version = or_unknown(report.schema_version);
    let problem = report
        .problem
        .as_ref()
        .map(|problem| format!(", {problem}"))
        .unwrap_or_default();
    format!(
        "database: {} (schema {version} of {}{problem})",
        report.path, report.supported
    )
}

fn scope_line(report: &ScopeReport) -> String {
    let root = || or_unknown(report.root.as_deref());
    match report.kind {
        "checkout" => format!("scope: checkout {}", root()),
        "worktree" => {
            let worktree = or_unknown(report.worktree.as_deref());
            format!("scope: worktree {worktree} of {}", root())
        }
        kind => format!("scope: {kind}"),
    }
}

fn server_line(report: &ServerReport) -> String {
    match report {
        ServerReport::NotRunning => "server: not running".to_owned(),
        ServerReport::Running {
            address,
            version,
            pid,
        } => format!(
            "server: running at {address}, version {}, pid {}",
            or_unknown(version.as_deref()),
            or_unknown(*pid)
        ),
        ServerReport::Unreachable { problem } => format!("server: unreachable: {problem}"),
    }
}

fn or_unknown(value: Option<impl ToString>) -> String {
    value.map_or_else(|| "unknown".to_owned(), |value| value.to_string())
}
