//! Shell completions for a tool's own command line.

use belay_core::{Render, Style};
use clap::Command;
use clap_complete::{Shell, generate};

/// The completion script of a tool for one shell.
///
/// It is written out unchanged in both output formats, so `tool completions
/// bash` can be redirected into a file or passed to `source`.
#[derive(Debug, Clone, PartialEq, Eq, belay_core::Report)]
#[report(done)]
pub struct Completions(String);

impl Completions {
    /// The script for `shell` that completes the program called `bin_name`
    /// with the arguments of `command`, whose subcommands it lists.
    ///
    /// `command` is a tool's `Root::command()`. Build it the way
    /// [`Cli::parse`](crate::Cli::parse) does, with
    /// [`usage_in_typed_order`](crate::usage_in_typed_order), when the usage
    /// lines matter; completions do not use them.
    pub fn new(mut command: Command, shell: Shell, bin_name: &str) -> Completions {
        let mut script = Vec::new();
        generate(shell, &mut command, bin_name, &mut script);
        // clap_complete writes UTF-8 from the names and help of the command.
        Completions(String::from_utf8_lossy(&script).into_owned())
    }

    /// The script.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Render for Completions {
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

#[cfg(test)]
mod tests {
    use clap::{Arg, Command};

    use super::*;

    #[test]
    fn every_shell_completes_the_tool_and_its_subcommands() {
        let command = Command::new("demo")
            .subcommand(Command::new("put").arg(Arg::new("name")))
            .subcommand(Command::new("list"));
        for shell in [
            Shell::Bash,
            Shell::Zsh,
            Shell::Fish,
            Shell::Elvish,
            Shell::PowerShell,
        ] {
            let script = Completions::new(command.clone(), shell, "demo");
            assert!(script.as_str().contains("demo"), "{shell}");
            assert!(script.as_str().contains("put"), "{shell}");
        }
    }
}
