//! Command records, errors, identity, output format and result types shared by
//! belay crates. Nothing here reads from the process; callers pass an [`Env`].
//!
//! Enums that grow are `#[non_exhaustive]`, so a new variant is not a breaking
//! change: `Category`, `Status`, `FormatReason` and `RoleReason`. Matching on
//! one from another crate needs a wildcard arm. `Format` (JSON or text) and
//! `ServerReport` (the states a server can be in) are closed; a new variant of
//! either is a deliberate breaking change.

mod diagnostics;
mod error;
mod exit;
mod format;
mod identity;
mod paths;
mod progress;
mod render;
mod report;
mod spec;

pub use diagnostics::{
    DatabaseReport, Diagnostics, FormatReport, PathReport, RoleReport, ScopeReport, ServerReport,
};
pub use error::{Categorize, Category, ErrorBody};
pub use exit::{EXIT_TABLE, ExitRow};
pub use format::{Format, FormatReason, ResolveError, decide};
pub use identity::{
    AGENT_MARKERS, Caller, Env, IdentityFlags, Role, RoleReason, ToolInfo, resolve,
};
pub use paths::{PathError, cache_dir, config_path, follow_links, xdg_base};
pub use progress::{NoProgress, Progress};
pub use render::{RawText, Render, Reply, Style};
pub use report::{Report, Status, Warning};
pub use spec::{CommandSpec, RolesAllowed, Specs};

// The derive for the [`Report`] trait; derive and trait share the name.
pub use belay_macros::Report;
// The derive for the [`Specs`] trait; derive and trait share the name.
pub use belay_macros::Specs;
