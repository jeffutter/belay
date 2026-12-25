//! What a binary writes, and the status it ends with.

mod common;

use std::process::Stdio;

use common::{Run, TOOL, command, run};
use serde_json::json;

fn tool(args: &[&str]) -> Run {
    run(TOOL, args, &[])
}

#[test]
fn each_outcome_prints_its_result_and_exits_with_its_status() {
    for (outcome, status) in [("done", 0), ("timed-out", 7), ("findings", 1)] {
        let json = tool(&["ok", "--outcome", outcome]);
        assert_eq!(json.status, Some(status), "{outcome}");
        assert_eq!(json.out(), format!("{{\"outcome\":\"{outcome}\"}}\n"));
        assert_eq!(json.stderr, "");

        let text = tool(&["--text", "ok", "--outcome", outcome]);
        assert_eq!(text.status, Some(status), "{outcome}");
        assert_eq!(text.out(), format!("outcome: {outcome}\n"));
    }
}

#[test]
fn each_category_exits_with_its_status_and_code() {
    for (code, status) in [
        ("failure", 1),
        ("usage", 2),
        ("not_found", 3),
        ("invalid", 4),
        ("refused", 4),
        ("conflict", 5),
        ("storage", 8),
        ("busy", 8),
        ("unavailable", 6),
    ] {
        let json = tool(&["fail", code]);
        assert_eq!(json.status, Some(status), "{code}");
        assert_eq!(json.out(), "");
        assert_eq!(json.error(), (code.to_owned(), "failed".to_owned()));

        let text = tool(&["fail", code, "--text"]);
        assert_eq!(text.status, Some(status), "{code}");
        assert_eq!(text.stderr, "error: failed\n");
    }
}

#[test]
fn warnings_follow_in_order_and_leave_the_result_parseable() {
    for format in ["--json", "--text"] {
        let run = tool(&["ok", "--warn", "first", "--warn", "second", format]);
        assert_eq!(run.status, Some(0));
        assert_eq!(run.stderr, "warning: first\nwarning: second\n");
        if format == "--json" {
            assert_eq!(run.out_json(), json!({"outcome": "done"}));
        } else {
            assert_eq!(run.out(), "outcome: done\n");
        }
    }
}

#[test]
fn raw_bytes_are_identical_in_both_formats() {
    for format in ["--json", "--text"] {
        let run = tool(&["raw", format]);
        assert_eq!(run.status, Some(0));
        assert_eq!(run.stdout, b"raw\x00\xff", "{format}");
    }
}

#[test]
fn a_closed_pipe_ends_quietly() {
    for args in [&["big"][..], &["big", "--text"]] {
        let mut child = command(TOOL)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // The result is larger than a pipe holds, so a write fails however the
        // two processes are scheduled.
        drop(child.stdout.take());
        let run: Run = child.wait_with_output().unwrap().into();
        assert_eq!(run.status, Some(0), "{args:?}");
        assert_eq!(run.stderr, "", "{args:?}");
    }
}

#[test]
fn help_as_usage_exits_2() {
    let run = tool(&[]);
    assert_eq!(run.status, Some(2));
    assert!(run.out().contains("Commands:"), "{}", run.out());
}

#[test]
fn the_current_directory_is_reported() {
    let run = tool(&["cwd"]);
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    let cwd = std::env::current_dir().unwrap();
    assert_eq!(run.out_json(), json!({"cwd": cwd.to_str().unwrap()}));
}

#[test]
fn a_removed_current_directory_is_a_storage_error() {
    let directory = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("removed-cwd-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    // The shell removes the directory it is in, then becomes the tool.
    let run: Run = command("sh")
        .args(["-c", r#"cd "$1" && rmdir "$1" && exec "$2" cwd"#, "sh"])
        .arg(&directory)
        .arg(TOOL)
        .env("PATH", std::env::var_os("PATH").unwrap())
        .output()
        .unwrap()
        .into();
    assert_eq!(run.status, Some(8), "{}", run.stderr);
    assert_eq!(run.out(), "");
    let (code, message) = run.error();
    assert_eq!(code, "storage");
    assert!(
        message.starts_with("cannot read the current directory: "),
        "{message}"
    );
}

/// The reader of standard error may be gone before a tool logs, which must
/// change nothing else.
#[test]
fn a_log_line_to_a_closed_standard_error_changes_nothing_else() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = common::command(common::TOOL)
        .args(["progress", "--noise", "--text"])
        .stderr(writer)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{:?}", output.status);
    assert_eq!(output.stdout, b"outcome: done\n");
}
