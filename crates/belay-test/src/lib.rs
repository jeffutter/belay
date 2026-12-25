//! Test helpers for a tool built on belay: checks of its built binary, and
//! assertions on the output of a command.
//!
//! [`check_binary`] covers what every tool shares, and runs each of its checks
//! through [`isolated_command`], which builds a command that sees none of the
//! caller's settings. A tool adds its own checks with the same helper, and
//! [`run_in_terminals`] runs one command with a pseudo-terminal on the streams
//! it names, which is how a tool tests what it does when standard input or an
//! output stream is a terminal.

mod assert;
mod pty;

use std::{
    ffi::OsString,
    fmt, fs,
    path::{self, Path, PathBuf},
    process::Command,
    time::Duration,
};

use belay_core::{AGENT_MARKERS, Category, ToolInfo};
use serde_json::Value;
use tempfile::TempDir;

pub use assert::{assert_error, assert_status};
pub use pty::{Captured, Terminals, run_in_terminals};

/// A built tool and two command lines to check it with.
pub struct Binary<'a> {
    pub path: &'a Path,
    pub tool: &'a ToolInfo,
    /// Arguments that succeed on an empty database and print a result, such as
    /// `["list"]`.
    ///
    /// The result in the text format must not read as one JSON value, since that
    /// is how the two formats are told apart. A bare number such as a count of
    /// `0`, `true`, or a quoted string does; choose a command that prints more.
    pub ok: &'a [&'a str],
    /// Arguments that are a parse error.
    pub bad: &'a [&'a str],
}

const PIPES: Terminals = Terminals {
    stdin: false,
    stdout: false,
    stderr: false,
};
const STDOUT_TERMINAL: Terminals = Terminals {
    stdin: false,
    stdout: true,
    stderr: false,
};
const STDERR_TERMINAL: Terminals = Terminals {
    stdin: false,
    stdout: false,
    stderr: true,
};

/// The marker that stands for "an agent is calling" where one is enough.
const MARKER: (&str, &str) = (AGENT_MARKERS[0], "1");

const TIMEOUT: Duration = Duration::from_secs(10);

/// The directories of a run that stand for `HOME` and the XDG base
/// directories.
const HOME: &str = "home";
const CONFIG_HOME: &str = "config";
const CACHE_HOME: &str = "cache";
const DATA_HOME: &str = "data";
const STATE_HOME: &str = "state";

/// The variables of the caller that no run may see, beyond the tool's own,
/// every `GIT_*` variable, [`AGENT_MARKERS`], `CLAUDE_CODE_SESSION_ID` and
/// `NO_COLOR`.
///
/// The terminal libraries read these to decide on colour, escapes and glyphs,
/// so a run must not inherit them from the terminal or the machine that
/// started the test.
const SCRUBBED: [&str; 11] = [
    "TERM",
    "COLORTERM",
    "CLICOLOR",
    "CLICOLOR_FORCE",
    "CI",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    // These have no directory of the run to point at.
    "XDG_RUNTIME_DIR",
    "XDG_CONFIG_DIRS",
    "XDG_DATA_DIRS",
];

/// Runs the built tool and checks the behavior that every tool shares: how it
/// reports a parse error, how it chooses between text and JSON, and how it
/// generates and checks its skill file.
///
/// Every run starts in its own temporary directory, which also holds `HOME`,
/// the XDG base directories and the database named by `<PREFIX>_DB`, and sees
/// none of the caller's settings, as [`isolated_command`] describes. The tool
/// must have the command `skill [--check <PATH>]`, and `skill` must print a
/// file whose header, between two `---` lines, names the tool.
///
/// The format checks give the stream under test a pseudo-terminal: on a pipe
/// the format is JSON whatever the tool looks at.
///
/// # Panics
///
/// On the first check that fails, with a message that starts with the check's
/// name and a colon. Also when no pseudo-terminal can be opened.
pub fn check_binary(b: Binary<'_>) {
    // Absolute because each run changes directory. Symbolic links are kept: a
    // tool may act on the name it was started under.
    let path = path::absolute(b.path)
        .unwrap_or_else(|error| panic!("cannot resolve {}: {error}", b.path.display()));
    let checker = Checker { path, tool: b.tool };

    checker.parse_errors(b.bad);
    checker.formats(b.ok);
    if let Some(human) = b.tool.human_role {
        checker.role_format(human, b.ok);
    }
    checker.skill();
}

struct Checker<'a> {
    path: PathBuf,
    tool: &'a ToolInfo,
}

impl Checker<'_> {
    fn parse_errors(&self, bad: &[&str]) {
        let run = self.run("parse-error", PIPES, bad, &[]);
        run.require_exit(Category::Usage.exit());
        run.require(run.captured.stdout.is_empty(), "stdout must be empty");
        run.require_usage_error();

        let run = self.run("error-text-control", STDERR_TERMINAL, bad, &[]);
        run.require(
            run.captured.stderr.starts_with(b"error: "),
            "stderr must start with \"error: \" on a terminal",
        );

        self.run("error-marker", STDERR_TERMINAL, bad, &[MARKER])
            .require_usage_error();
    }

    fn formats(&self, ok: &[&str]) {
        self.run("text-control", STDOUT_TERMINAL, ok, &[])
            .require_text();

        for marker in AGENT_MARKERS {
            self.run("marker", STDOUT_TERMINAL, ok, &[(marker, "1")])
                .require_json();
        }

        let flagged = |flag| [ok, &[flag]].concat();
        self.run(
            "format-flags",
            STDOUT_TERMINAL,
            &flagged("--text"),
            &[MARKER],
        )
        .require_text();
        self.run("format-flags", STDOUT_TERMINAL, &flagged("--json"), &[])
            .require_json();

        let variable = format!("{}_FORMAT", self.tool.env_prefix);
        let text = [MARKER, (variable.as_str(), "text")];
        self.run("format-variable", STDOUT_TERMINAL, ok, &text)
            .require_text();
        let json = [(variable.as_str(), "json")];
        self.run("format-variable", STDOUT_TERMINAL, ok, &json)
            .require_json();
    }

    /// The format follows the caller's surroundings, never the role.
    fn role_format(&self, human: &str, ok: &[&str]) {
        let with_role = |role| [&["--role", role], ok].concat();
        self.run("role-format", STDOUT_TERMINAL, &with_role(human), &[MARKER])
            .require_json();
        self.run("role-format", STDOUT_TERMINAL, &with_role("agent"), &[])
            .require_text();
    }

    fn skill(&self) {
        let files = temporary_directory("skill-stale");
        let stale = files.path().join("stale.md");
        write("skill-stale", &stale, b"stale");
        let stale = utf8("skill-stale", &stale);
        let args = ["skill", "--check", stale];
        let run = self.run("skill-stale", PIPES, &args, &[]);
        run.require_exit(1);
        run.require_result();

        let run = self.run("skill-current", PIPES, &["skill"], &[]);
        run.require_exit(0);
        run.require_result();
        let header = format!("name: {}", self.tool.name);
        let printed = String::from_utf8_lossy(&run.captured.stdout);
        let mut lines = printed.lines();
        run.require(
            lines.next() == Some("---")
                && lines
                    .take_while(|&line| line != "---")
                    .any(|line| line == header),
            &format!("the skill must start with a header that holds \"{header}\""),
        );
        let current = files.path().join("current.md");
        write("skill-current", &current, &run.captured.stdout);
        let current = utf8("skill-current", &current);
        self.run("skill-current", PIPES, &["skill", "--check", current], &[])
            .require_exit(0);
    }

    /// Runs the tool once, in a directory of its own, with `variables` added to
    /// the isolated environment.
    fn run<'a>(
        &self,
        check: &'static str,
        terminals: Terminals,
        args: &'a [&'a str],
        variables: &'a [(&'a str, &'a str)],
    ) -> Run<'a> {
        let directory = temporary_directory(check);
        // Canonical, so that the paths in the variables agree with the working
        // directory as the tool reads it.
        let root = directory
            .path()
            .canonicalize()
            .unwrap_or_else(|error| panic!("{check}: cannot resolve a directory: {error}"));
        let inherited = std::env::vars_os().map(|(name, _)| name);
        let mut command = isolated_from(&self.path, self.tool, &root, inherited, &[]);
        for name in [HOME, CONFIG_HOME, CACHE_HOME, DATA_HOME, STATE_HOME] {
            fs::create_dir(root.join(name)).unwrap_or_else(|error| {
                panic!("{check}: cannot create a directory for a run: {error}")
            });
        }
        command.args(args).envs(variables.iter().copied());

        let captured = pty::run_in_terminals(command, terminals, TIMEOUT).unwrap_or_else(|error| {
            panic!("{check}: {error}\narguments: {args:?}\nvariables: {variables:?}")
        });
        Run {
            check,
            args,
            variables,
            captured,
        }
    }
}

/// A command for the tool at `path` that runs in `directory` and sees none of
/// the caller's settings, so that the machine and the session that start a test
/// cannot change what it checks.
///
/// It removes the tool's own variables `<PREFIX>_*`, every `GIT_*` variable,
/// [`AGENT_MARKERS`], `CLAUDE_CODE_SESSION_ID`, `NO_COLOR`, `CLICOLOR`,
/// `CLICOLOR_FORCE`, `COLORTERM`, `TERM`, `CI`, `LANG`, `LC_ALL`, `LC_CTYPE`,
/// `XDG_RUNTIME_DIR`, `XDG_CONFIG_DIRS` and `XDG_DATA_DIRS`. It sets `HOME`,
/// `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME` and
/// `<PREFIX>_DB` inside `directory`, and starts there. A
/// relative `directory`, and a relative `path` that contains a `/`, are
/// resolved against the current directory, not the one of the run. None of the
/// directories is created: a tool creates what it writes to, and a test creates
/// what the tool only reads.
///
/// A tool that runs git, through `belay-git` or itself, therefore reads no
/// repository or setting that the caller's variables name, and no user
/// configuration. `GIT_CONFIG_NOSYSTEM=1` turns off the system configuration
/// too.
///
/// `scrub` names further variables to remove, such as one whose value the tool
/// reads and that differs between machines. What they share with the list above
/// belongs in belay, not in every tool's tests.
///
/// The command is not run or configured any further, so a caller adds its own
/// arguments, streams and overrides afterwards. To set a variable rather than
/// remove it, use [`Command::env`] on the result: an override needs no place in
/// the list.
pub fn isolated_command(path: &Path, tool: &ToolInfo, directory: &Path, scrub: &[&str]) -> Command {
    let inherited = std::env::vars_os().map(|(name, _)| name);
    isolated_from(path, tool, directory, inherited, scrub)
}

/// The same, with `inherited` naming the variables of this process instead of
/// the ones read from it. A seam for the unit test.
fn isolated_from(
    path: &Path,
    tool: &ToolInfo,
    directory: &Path,
    inherited: impl IntoIterator<Item = OsString>,
    scrub: &[&str],
) -> Command {
    // Absolute, because the run starts in it and the variables below name paths
    // under it. An empty or unresolvable one is left for the spawn to report.
    let directory = &path::absolute(directory).unwrap_or_else(|_| directory.to_owned());
    // The same for a relative path to the program. A bare name is looked up in
    // `PATH`, so it stays as it is.
    let path = if path.as_os_str().as_encoded_bytes().contains(&b'/') {
        path::absolute(path).unwrap_or_else(|_| path.to_owned())
    } else {
        path.to_owned()
    };
    let prefix = format!("{}_", tool.env_prefix);
    let mut command = Command::new(path);
    for name in inherited {
        let bytes = name.as_encoded_bytes();
        if bytes.starts_with(prefix.as_bytes()) || bytes.starts_with(b"GIT_") {
            command.env_remove(name);
        }
    }
    for name in AGENT_MARKERS
        .into_iter()
        .chain(["CLAUDE_CODE_SESSION_ID", "NO_COLOR"])
        .chain(SCRUBBED)
        .chain(scrub.iter().copied())
    {
        command.env_remove(name);
    }
    command
        .env("HOME", directory.join(HOME))
        .env("XDG_CONFIG_HOME", directory.join(CONFIG_HOME))
        .env("XDG_CACHE_HOME", directory.join(CACHE_HOME))
        .env("XDG_DATA_HOME", directory.join(DATA_HOME))
        .env("XDG_STATE_HOME", directory.join(STATE_HOME))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            format!("{prefix}DB"),
            directory.join(format!("{}.db", tool.name)),
        )
        .current_dir(directory);
    command
}

fn temporary_directory(check: &str) -> TempDir {
    tempfile::tempdir()
        .unwrap_or_else(|error| panic!("{check}: cannot create a temporary directory: {error}"))
}

fn write(check: &str, path: &Path, bytes: &[u8]) {
    fs::write(path, bytes)
        .unwrap_or_else(|error| panic!("{check}: cannot write {}: {error}", path.display()));
}

fn utf8<'a>(check: &str, path: &'a Path) -> &'a str {
    path.to_str()
        .unwrap_or_else(|| panic!("{check}: {} is not UTF-8", path.display()))
}

/// One finished run of a check.
struct Run<'a> {
    check: &'static str,
    args: &'a [&'a str],
    variables: &'a [(&'a str, &'a str)],
    captured: Captured,
}

impl Run<'_> {
    fn require(&self, holds: bool, expected: &str) {
        assert!(holds, "{}: {expected}\n{self}", self.check);
    }

    fn require_exit(&self, code: u8) {
        self.require(
            self.captured.status.code() == Some(code.into()),
            &format!("the exit status must be {code}"),
        );
    }

    /// Success with something on standard output.
    fn require_result(&self) {
        self.require(!self.captured.stdout.is_empty(), "stdout must not be empty");
    }

    /// A successful result that is not a JSON value.
    fn require_text(&self) {
        self.require_exit(0);
        self.require_result();
        self.require(
            json(&self.captured.stdout).is_none(),
            "stdout must be text, not JSON",
        );
    }

    /// A successful result that is one JSON value.
    fn require_json(&self) {
        self.require_exit(0);
        self.require(
            json(&self.captured.stdout).is_some(),
            "stdout must be one JSON value",
        );
    }

    fn require_usage_error(&self) {
        let code = Category::Usage.code();
        self.require(
            json(&self.captured.stderr).is_some_and(|body| body["error"]["code"] == code),
            &format!("stderr must be a JSON error with the code {code}"),
        );
    }
}

impl fmt::Display for Run<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "arguments: {:?}", self.args)?;
        writeln!(f, "variables: {:?}", self.variables)?;
        writeln!(f, "exit status: {}", self.captured.status)?;
        let stdout = String::from_utf8_lossy(&self.captured.stdout);
        writeln!(f, "stdout: {stdout}")?;
        let stderr = String::from_utf8_lossy(&self.captured.stderr);
        write!(f, "stderr: {stderr}")
    }
}

/// `bytes` as one JSON value, if that is all they hold.
fn json(bytes: &[u8]) -> Option<Value> {
    serde_json::from_slice(bytes).ok()
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{BTreeSet, HashMap},
        ffi::OsStr,
    };

    use super::*;

    #[test]
    fn a_command_drops_the_settings_of_the_caller() {
        let tool = ToolInfo {
            name: "demo",
            env_prefix: "DEMO",
            human_role: None,
            version: "1",
        };
        let inherited = [
            "DEMO_FORMAT",
            "DEMO_DB",
            "DEMONSTRATION",
            "PATH",
            "GIT_INDEX_FILE",
            "GIT_CONFIG_PARAMETERS",
            "GIT_CONFIG_NOSYSTEM",
        ]
        .map(OsString::from);
        let directory = Path::new("/work");
        let command = isolated_from(
            Path::new("/bin/demo"),
            &tool,
            directory,
            inherited,
            &["SOMETHING_LOCAL"],
        );
        let changes: HashMap<_, _> = command.get_envs().collect();

        let removed = [
            "DEMO_FORMAT",
            "GIT_INDEX_FILE",
            "GIT_CONFIG_PARAMETERS",
            "CLAUDE_CODE_SESSION_ID",
            "NO_COLOR",
            "SOMETHING_LOCAL",
        ];
        for name in removed.into_iter().chain(AGENT_MARKERS).chain(SCRUBBED) {
            assert_eq!(changes.get(OsStr::new(name)), Some(&None), "{name}");
        }
        let set = [
            ("HOME", "/work/home"),
            ("XDG_CONFIG_HOME", "/work/config"),
            ("XDG_CACHE_HOME", "/work/cache"),
            ("XDG_DATA_HOME", "/work/data"),
            ("XDG_STATE_HOME", "/work/state"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("DEMO_DB", "/work/demo.db"),
        ];
        for (name, value) in set {
            let expected = Some(&Some(OsStr::new(value)));
            assert_eq!(changes.get(OsStr::new(name)), expected, "{name}");
        }
        assert_eq!(
            changes.len(),
            removed.len() + AGENT_MARKERS.len() + SCRUBBED.len() + set.len()
        );
        assert_eq!(command.get_current_dir(), Some(directory));
    }

    /// The command starts in the directory, so a relative one in a variable
    /// would be read from inside it.
    #[test]
    fn a_relative_directory_is_resolved_against_the_current_one() {
        let tool = ToolInfo {
            name: "demo",
            env_prefix: "DEMO",
            human_role: None,
            version: "1",
        };
        let command = isolated_command(Path::new("/bin/demo"), &tool, Path::new("work"), &[]);
        let expected = std::env::current_dir().unwrap().join("work");
        assert_eq!(command.get_current_dir(), Some(expected.as_path()));
        let changes: HashMap<_, _> = command.get_envs().collect();
        let home = expected.join("home");
        assert_eq!(
            changes.get(OsStr::new("HOME")),
            Some(&Some(home.as_os_str()))
        );
    }

    /// The command starts in the directory, so a relative path to the program
    /// would be looked for there. A bare name is left to `PATH`.
    #[test]
    fn a_relative_program_path_is_resolved_against_the_current_one() {
        let tool = ToolInfo {
            name: "demo",
            env_prefix: "DEMO",
            human_role: None,
            version: "1",
        };
        let program = |path: &str| {
            let command = isolated_command(Path::new(path), &tool, Path::new("/work"), &[]);
            PathBuf::from(command.get_program())
        };
        let current = std::env::current_dir().unwrap();
        assert_eq!(program("out/demo"), current.join("out/demo"));
        assert_eq!(program("./demo"), current.join("demo"));
        assert_eq!(program("demo"), PathBuf::from("demo"));
        assert_eq!(program("/bin/demo"), PathBuf::from("/bin/demo"));
    }

    /// Fails when a belay crate names a base directory variable that a run
    /// neither sets nor removes, so that it would still point at the caller's
    /// own.
    #[test]
    fn every_base_directory_variable_of_belay_is_set_for_a_run() {
        fn sources(directory: &Path, found: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    sources(&path, found);
                } else if path.extension() == Some(OsStr::new("rs")) {
                    found.push(path);
                }
            }
        }
        let mut files = Vec::new();
        for entry in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap() {
            let krate = entry.unwrap().path();
            if !krate.ends_with("belay-test") {
                sources(&krate.join("src"), &mut files);
            }
        }
        let mut names = BTreeSet::new();
        for file in files {
            let text = fs::read_to_string(file).unwrap();
            // Every quoted name, such as the argument of `xdg_base`.
            for quoted in text.split("\"XDG_").skip(1) {
                let rest: String = quoted
                    .chars()
                    .take_while(|c| c.is_ascii_uppercase() || *c == '_')
                    .collect();
                names.insert(format!("XDG_{rest}"));
            }
        }
        assert!(names.contains("XDG_CONFIG_HOME"), "{names:?}");

        let tool = ToolInfo {
            name: "demo",
            env_prefix: "DEMO",
            human_role: None,
            version: "1",
        };
        let command = isolated_command(Path::new("/bin/demo"), &tool, Path::new("/work"), &[]);
        let changes: HashMap<_, _> = command.get_envs().collect();
        for name in names {
            let change = changes.get(OsStr::new(&name));
            assert!(
                change.is_some_and(|value| {
                    value.is_none_or(|value| Path::new(value).starts_with("/work"))
                }),
                "{name} is neither removed nor set inside the directory of a run"
            );
        }
    }
}
