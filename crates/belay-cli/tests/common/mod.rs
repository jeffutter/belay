//! Running the test tools with an environment the test controls.

// Each test binary includes this module and uses a different part of it.
#![allow(dead_code)]

use std::process::{Command, Output, Stdio};

use serde_json::Value;

/// The test tool with identity.
pub const TOOL: &str = env!("CARGO_BIN_EXE_belay-testtool");

/// `program` with no variables and no input.
pub fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    command.env_clear().stdin(Stdio::null());
    command
}

/// What one run left behind.
pub struct Run {
    pub status: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl From<Output> for Run {
    fn from(output: Output) -> Self {
        Self {
            status: output.status.code(),
            stdout: output.stdout,
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }
}

impl Run {
    pub fn out(&self) -> &str {
        std::str::from_utf8(&self.stdout).unwrap()
    }

    pub fn out_json(&self) -> Value {
        serde_json::from_str(self.out()).unwrap()
    }

    /// The code and message of the error body that is all of standard error.
    pub fn error(&self) -> (String, String) {
        let body: Value = serde_json::from_str(&self.stderr)
            .unwrap_or_else(|error| panic!("{error}: {}", self.stderr));
        let field = |name: &str| body["error"][name].as_str().unwrap().to_owned();
        (field("code"), field("message"))
    }

    /// Asserts a usage failure reported as JSON, and returns its message.
    pub fn json_usage(&self) -> String {
        assert_eq!(self.status, Some(2), "{}", self.stderr);
        assert_eq!(self.out(), "");
        let (code, message) = self.error();
        assert_eq!(code, "usage");
        assert!(!message.starts_with("error: "), "{message}");
        assert!(!message.ends_with('\n'), "{message:?}");
        message
    }

    /// Asserts a usage failure reported as text.
    pub fn text_usage(&self) {
        assert_eq!(self.status, Some(2), "{}", self.stderr);
        assert_eq!(self.out(), "");
        assert!(self.stderr.starts_with("error: "), "{}", self.stderr);
        assert!(
            !self.stderr.starts_with("error: error: "),
            "{}",
            self.stderr
        );
    }
}

/// Runs `program` with only the variables `vars`.
pub fn run(program: &str, args: &[&str], vars: &[(&str, &str)]) -> Run {
    command(program)
        .args(args)
        .envs(vars.iter().copied())
        .output()
        .unwrap()
        .into()
}
