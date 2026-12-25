use std::{
    os::unix::{fs::symlink, process::ExitStatusExt},
    panic::{self, UnwindSafe},
    path::Path,
    process::{Command, ExitStatus, Output},
};

use belay_core::{AGENT_MARKERS, Category, Status, ToolInfo};
use belay_test::{Binary, assert_error, assert_status, check_binary};

const FAKETOOL: &str = env!("CARGO_BIN_EXE_belay-faketool");

const TOOL: ToolInfo = ToolInfo {
    name: "faketool",
    env_prefix: "FAKETOOL",
    human_role: Some("human"),
    version: env!("CARGO_PKG_VERSION"),
};

fn check(path: &Path, tool: &ToolInfo) {
    check_binary(Binary {
        path,
        tool,
        ok: &["ok"],
        bad: &["--nope"],
    });
}

/// Checks the faketool started through a link named `broken-<variant>`.
fn check_broken(variant: &str, tool: &ToolInfo) -> Result<(), String> {
    let directory = tempfile::tempdir().unwrap();
    let link = directory.path().join(format!("broken-{variant}"));
    symlink(FAKETOOL, &link).unwrap();
    panic_message(|| check(&link, tool))
}

/// The message of the panic that `run` ends in, as an error.
fn panic_message(run: impl FnOnce() + UnwindSafe) -> Result<(), String> {
    panic::catch_unwind(run).map_err(|payload| {
        let formatted = payload.downcast_ref::<String>().cloned();
        formatted
            .or_else(|| payload.downcast_ref::<&str>().map(|&text| text.to_owned()))
            .expect("a panic with a message")
    })
}

#[test]
fn the_correct_tool_passes() {
    check(Path::new(FAKETOOL), &TOOL);
}

#[test]
fn a_relative_path_is_resolved_before_the_directory_changes() {
    // Tests run in the package directory, so the link is made below it.
    let directory = tempfile::tempdir_in(".").unwrap();
    let link = Path::new(directory.path().file_name().unwrap()).join("faketool");
    symlink(FAKETOOL, &link).unwrap();
    check(&link, &TOOL);
}

#[test]
fn each_broken_tool_fails_its_check() {
    // The link's suffix, and the check that must report it.
    let variants = [
        ("parse-error", "parse-error"),
        ("error-text-control", "error-text-control"),
        ("error-marker", "error-marker"),
        ("text-control", "text-control"),
        ("marker", "marker"),
        ("format-flags", "format-flags"),
        ("format-variable", "format-variable"),
        ("role-format", "role-format"),
        ("role-format-agent", "role-format"),
        ("skill-stale", "skill-stale"),
        ("skill-current", "skill-current"),
        ("skill-empty", "skill-current"),
        ("skill-header", "skill-current"),
    ];
    for (variant, name) in variants {
        let message = check_broken(variant, &TOOL)
            .expect_err(&format!("broken-{variant} passed every check"));
        // The start, because some names are inside others.
        assert!(
            message.starts_with(&format!("{name}: ")),
            "broken-{variant}: {message}"
        );
        for part in ["arguments: ", "exit status: ", "stdout: ", "stderr: "] {
            assert!(message.contains(part), "broken-{variant}: {message}");
        }
    }
}

#[test]
fn role_format_is_skipped_without_a_human_role() {
    let tool = ToolInfo {
        human_role: None,
        ..TOOL
    };
    assert_eq!(check_broken("role-format", &tool), Ok(()));
}

const POLLUTED: &str = "the_correct_tool_passes_in_a_polluted_environment";

/// Run by [`check_binary_ignores_the_environment_of_the_test`], which sets the
/// variables: a test must not change those of its own process.
#[test]
#[ignore = "run by another test, in an environment it prepares"]
fn the_correct_tool_passes_in_a_polluted_environment() {
    check(Path::new(FAKETOOL), &TOOL);
}

#[test]
fn check_binary_ignores_the_environment_of_the_test() {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", POLLUTED, "--ignored"]);
    for marker in AGENT_MARKERS {
        command.env(marker, "1");
    }
    command.envs([
        ("FAKETOOL_FORMAT", "bogus"),
        ("FAKETOOL_ROLE", "bogus"),
        ("FAKETOOL_DB", "/nonexistent/x.db"),
        ("CLAUDE_CODE_SESSION_ID", "outer"),
        ("NO_COLOR", "1"),
        ("XDG_CONFIG_HOME", "/nonexistent/config"),
        ("XDG_CACHE_HOME", "/nonexistent/cache"),
        ("XDG_STATE_HOME", "/nonexistent/state"),
        ("XDG_RUNTIME_DIR", "/nonexistent/runtime"),
        ("XDG_CONFIG_DIRS", "/nonexistent/configs"),
        ("GIT_DIR", "/nonexistent/git"),
        ("GIT_INDEX_FILE", "/nonexistent/index"),
    ]);
    let output = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    // A name that matches no test also succeeds.
    assert!(stdout.contains("test result: ok. 1 passed"), "{stdout}");
}

fn output(code: i32, stdout: &str, stderr: &str) -> Output {
    Output {
        // A wait status holds the exit code in its second byte.
        status: ExitStatus::from_raw(code << 8),
        stdout: stdout.into(),
        stderr: stderr.into(),
    }
}

const INVALID: &str = "{\"error\":{\"code\":\"invalid\",\"message\":\"no\"}}\n";

#[test]
fn assert_error_accepts_a_matching_failure() {
    assert_error(&output(4, "", INVALID), Category::Invalid);
    let warned = format!("warning: old file\n{INVALID}");
    assert_error(&output(4, "", &warned), Category::Invalid);
}

#[test]
fn assert_error_rejects_each_difference() {
    let followed = format!("{INVALID}warning: too late\n");
    let cases = [
        ("wrong exit", output(5, "", INVALID), Category::Invalid),
        // Both categories exit with 4, so only the code tells them apart.
        ("wrong code", output(4, "", INVALID), Category::Refused),
        ("stdout", output(4, "{}", INVALID), Category::Invalid),
        ("no stderr", output(4, "", ""), Category::Invalid),
        ("text", output(4, "", "error: no\n"), Category::Invalid),
        ("not last", output(4, "", &followed), Category::Invalid),
    ];
    for (case, out, category) in cases {
        let result = panic_message(|| assert_error(&out, category));
        assert!(result.is_err(), "{case}");
    }
}

#[test]
fn assert_status_accepts_a_matching_result() {
    assert_status(&output(0, "ok\n", ""), Status::Done);
    assert_status(&output(7, "{}", "warning: slow\n"), Status::TimedOut);
}

#[test]
fn assert_status_rejects_each_difference() {
    let cases = [
        ("wrong exit", output(1, "ok\n", "")),
        ("empty stdout", output(0, "", "")),
    ];
    for (case, out) in cases {
        let result = panic_message(|| assert_status(&out, Status::Done));
        assert!(result.is_err(), "{case}");
    }
}
