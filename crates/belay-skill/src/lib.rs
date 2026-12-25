//! The agent skill of a tool: one Markdown file built from hand-written prose
//! and a command reference read from the `clap` tree and the command records,
//! so the reference cannot drift from the command line.
//!
//! A tool describes its skill with a [`Skill`], prints [`Skill::generate`] and
//! compares an installed file with [`Skill::check`]. Its tests call
//! [`testing::assert_prose_parses`], which keeps the commands in the prose
//! valid.

mod reference;
mod template;
pub mod testing;

use std::io;
use std::path::{Path, PathBuf};

use belay_core::{
    Categorize, Category, CommandSpec, Render, Report, Status, Style, ToolInfo, Warning,
};
use serde::Serialize;
use thiserror::Error;

/// What a tool's skill is made of.
#[derive(Debug, Clone)]
pub struct Skill<'a> {
    pub tool: &'a ToolInfo,
    /// When an agent should use the skill, on one line.
    pub description: &'a str,
    /// The body. `{{name}}` stands for the slot of that name. It must use every
    /// slot of `slots` and the two built-in ones: `reference`, the command
    /// reference, and `input`, how to pass long text.
    pub template: &'a str,
    /// The tool's own slots, by name. Their trailing white space is dropped.
    pub slots: &'a [(&'a str, &'a str)],
    /// The tool's root command.
    pub command: clap::Command,
    /// The record of each command of `command`.
    pub specs: Vec<CommandSpec>,
    /// For an exit status, advice that replaces the one of
    /// [`EXIT_TABLE`](belay_core::EXIT_TABLE). It is written in one cell of a
    /// table: a `|` is escaped and a line break becomes a space.
    pub advice: &'a [(u8, &'a str)],
}

impl Skill<'_> {
    /// The complete skill file.
    ///
    /// # Errors
    ///
    /// Every [`enum@Error`] but [`Error::Read`]: the skill's parts do not fit
    /// together.
    pub fn generate(&self) -> Result<Generated, Error> {
        template::render(self).map(Generated)
    }

    /// Compares the file at `path`, byte for byte, with what
    /// [`Skill::generate`] gives.
    ///
    /// # Errors
    ///
    /// Those of [`Skill::generate`], and [`Error::Read`] for a file that exists
    /// and cannot be read.
    pub fn check(&self, path: &Path) -> Result<SkillCheck, Error> {
        let current = self.generate()?;
        let state = match std::fs::read(path) {
            Ok(installed) if installed == current.0.as_bytes() => SkillState::Current,
            Ok(_) => SkillState::Different,
            Err(error) if error.kind() == io::ErrorKind::NotFound => SkillState::Missing,
            Err(source) => {
                return Err(Error::Read {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        Ok(SkillCheck {
            path: path.to_string_lossy().into_owned(),
            state,
        })
    }
}

/// A generated skill file. It is written out unchanged in both output formats.
#[derive(Debug, Clone, PartialEq, Eq, belay_core::Report)]
#[report(done)]
pub struct Generated(pub String);

impl Render for Generated {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(&self.0)
    }

    fn text(&self, _: &Style) -> String {
        self.0.clone()
    }

    fn raw(&self) -> Option<&[u8]> {
        Some(self.0.as_bytes())
    }
}

/// How an installed skill file compares with the generated one.
///
/// Closed: a file is current, different or missing, and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillState {
    Current,
    Different,
    Missing,
}

/// The result of [`Skill::check`]. Anything but a current file is a finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillCheck {
    pub path: String,
    pub state: SkillState,
}

impl Report for SkillCheck {
    fn status(&self) -> Status {
        match self.state {
            SkillState::Current => Status::Done,
            SkillState::Different | SkillState::Missing => Status::Findings,
        }
    }

    fn warnings(&self) -> &[Warning] {
        &[]
    }
}

impl Render for SkillCheck {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, _: &Style) -> String {
        let state = match self.state {
            SkillState::Current => "current",
            SkillState::Different => "different",
            SkillState::Missing => "missing",
        };
        format!("{state}: {}", self.path)
    }
}

/// Why a skill could not be generated or checked.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("the skill template names an unknown slot {0}")]
    UnknownSlot(String),
    #[error("the skill template does not use the slot {0}")]
    UnusedSlot(String),
    #[error("the skill template has an unterminated slot")]
    UnterminatedSlot,
    #[error("the slot name {0} is built in")]
    ReservedSlot(String),
    #[error("the slot {0} is given twice")]
    DuplicateSlot(String),
    #[error("the skill description must be one line")]
    Description,
    #[error("advice names exit code {0}, which has no row")]
    UnknownExit(u8),
    #[error("the command {0} has no record")]
    MissingRecord(String),
    #[error("cannot read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

impl Categorize for Error {
    fn category(&self) -> Category {
        match self {
            Self::Read { .. } => Category::Storage,
            Self::UnknownSlot(_)
            | Self::UnusedSlot(_)
            | Self::UnterminatedSlot
            | Self::ReservedSlot(_)
            | Self::DuplicateSlot(_)
            | Self::Description
            | Self::UnknownExit(_)
            | Self::MissingRecord(_) => Category::Failure,
        }
    }
}
