use serde::Serialize;
use thiserror::Error;

use crate::{Categorize, Category, Env, ToolInfo};

/// The format of a command's output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Json,
    Text,
}

/// Why [`decide`] chose a [`Format`].
///
/// Matching on one needs a wildcard arm, because reasons may be added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FormatReason {
    /// `--json` or `--text`.
    Flag,
    /// The tool's format variable.
    Variable,
    /// The named agent marker is set.
    Marker(&'static str),
    Terminal,
    NotTerminal,
}

/// The format or the identity of a call cannot be worked out.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ResolveError {
    #[error("--json and --text cannot be used together")]
    BothFormats,
    #[error("{variable} must be {expected}, got {value:?}")]
    BadValue {
        variable: String,
        value: String,
        expected: String,
    },
}

impl Categorize for ResolveError {
    fn category(&self) -> Category {
        Category::Usage
    }
}

/// Chooses the output format. `json` and `text` are the two flags, and `is_tty`
/// says whether the output goes to a terminal. The first of these that applies
/// wins: a flag, the tool's `<PREFIX>_FORMAT` variable, an agent marker (JSON),
/// the terminal (text). Otherwise the format is JSON.
///
/// The variable is not read when a flag is given. The caller's role plays no
/// part.
pub fn decide(
    json: bool,
    text: bool,
    tool: &ToolInfo,
    env: &Env,
    is_tty: bool,
) -> Result<(Format, FormatReason), ResolveError> {
    match (json, text) {
        (true, true) => return Err(ResolveError::BothFormats),
        (true, false) => return Ok((Format::Json, FormatReason::Flag)),
        (false, true) => return Ok((Format::Text, FormatReason::Flag)),
        (false, false) => {}
    }
    let variable = format!("{}_FORMAT", tool.env_prefix);
    // `get_os`, so that a value that is not UTF-8 is rejected, not ignored.
    if let Some(value) = env.get_os(&variable) {
        let format = match value.to_str() {
            Some("json") => Format::Json,
            Some("text") => Format::Text,
            _ => {
                return Err(ResolveError::BadValue {
                    value: value.to_string_lossy().into_owned(),
                    variable,
                    expected: "json or text".to_owned(),
                });
            }
        };
        return Ok((format, FormatReason::Variable));
    }
    Ok(if let Some(marker) = env.marker() {
        (Format::Json, FormatReason::Marker(marker))
    } else if is_tty {
        (Format::Text, FormatReason::Terminal)
    } else {
        (Format::Json, FormatReason::NotTerminal)
    })
}
