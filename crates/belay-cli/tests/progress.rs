//! The progress display on terminal and non-terminal standard error.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::Stdio;
use std::time::Duration;

use belay_test::{Captured, Terminals, run_in_terminals};
use common::{TOOL, command};

const LIMIT: Duration = Duration::from_secs(20);

fn run(args: &[&str], vars: &[(&str, &str)], stderr_tty: bool) -> (Captured, String, String) {
    let mut command = command(TOOL);
    command
        .env("TERM", "xterm")
        .args(args)
        .envs(vars.iter().copied());
    let terminals = Terminals {
        stderr: stderr_tty,
        ..Terminals::default()
    };
    let captured = run_in_terminals(command, terminals, LIMIT).unwrap();
    let out = String::from_utf8(captured.stdout.clone()).unwrap();
    let err = String::from_utf8_lossy(&captured.stderr).into_owned();
    (captured, out, err)
}

#[test]
fn a_terminal_gets_a_bar_on_standard_error_only() {
    let (captured, out, err) = run(&["progress", "--text"], &[], true);
    assert!(captured.status.success() || captured.status.code() == Some(0));
    assert!(err.contains("step two"), "{err:?}");
    assert!(err.contains("2/3"), "{err:?}");
    assert!(!out.contains("step"), "{out:?}");
    assert_eq!(out, "outcome: done\n");
}

/// Draws are rate limited, so the last of many quick reports is drawn later.
#[test]
fn the_latest_step_is_drawn_while_the_command_stalls_on_it() {
    let (captured, _, err) = run(&["stall", "--text"], &[], true);
    assert!(captured.status.success(), "{err:?}");
    assert!(err.contains("500/501 the last file"), "{err:?}");
    // Nothing is drawn once the bar is gone.
    assert!(err.ends_with("\x1b[2K"), "{err:?}");
}

#[test]
fn a_pipe_gets_nothing() {
    let (_, out, err) = run(&["progress", "--text"], &[], false);
    assert!(!err.contains("step"), "{err:?}");
    assert!(!err.contains('\x1b'), "{err:?}");
    assert_eq!(out, "outcome: done\n");
}

#[test]
fn an_agent_gets_nothing() {
    let (_, _, err) = run(&["progress", "--text"], &[("CLAUDECODE", "1")], true);
    assert!(!err.contains("step"), "{err:?}");
    assert!(!err.contains('\x1b'), "{err:?}");
}

#[test]
fn the_json_format_gets_nothing() {
    let (_, out, err) = run(&["progress", "--json"], &[], true);
    assert!(!err.contains("step"), "{err:?}");
    assert!(!err.contains('\x1b'), "{err:?}");
    assert_eq!(out, "{\"outcome\":\"done\"}\n");
}

#[test]
fn no_color_leaves_the_bar_uncoloured() {
    let (_, _, err) = run(&["progress", "--text"], &[("NO_COLOR", "1")], true);
    assert!(err.contains("step two"), "{err:?}");
    assert!(!err.contains("\x1b[3"), "{err:?}");
    assert!(!err.contains("\x1b[9"), "{err:?}");
}

#[test]
fn a_log_line_and_a_warning_come_out_whole_and_the_warning_is_last() {
    let (_, _, err) = run(&["progress", "--text", "--noise"], &[], true);
    let screen = err.replace('\x1b', "<ESC>");
    let log = err.find("a log line").unwrap_or_else(|| panic!("{screen}"));
    let warning = err
        .find("warning: a warning\n")
        .unwrap_or_else(|| panic!("{screen}"));
    let result = err
        .find("warning: a result warning\n")
        .unwrap_or_else(|| panic!("{screen}"));
    assert!(log < warning && warning < result, "{screen}");
    // Nothing of a bar is left on a line a message is on.
    for line in err.split('\n') {
        for message in [
            "a log line",
            "warning: a warning",
            "warning: a result warning",
        ] {
            if let Some(at) = line.find(message) {
                let tail = &line[at..];
                assert!(!tail.contains("step"), "{screen}");
            }
        }
    }
}

#[test]
fn the_bar_is_gone_before_the_result_warnings() {
    let (_, _, err) = run(&["progress", "--text"], &[], true);
    let warning = err.find("warning: a result warning").unwrap();
    // The result is written once the bar is cleared, and none is drawn again.
    assert!(!err[warning..].contains("step"), "{err:?}");
    assert!(!err[warning..].contains("2/3"), "{err:?}");
}

#[test]
fn an_interrupt_leaves_the_terminal_clean() {
    let (captured, _, err) = run(&["progress", "--text", "--interrupt"], &[], true);
    assert_eq!(captured.status.signal(), Some(2), "{err:?}");
    // The last thing on the terminal is the clearing of the bar's line, and
    // the cursor was never hidden, so there is none to show again.
    assert!(err.contains("step two"), "a bar was drawn: {err:?}");
    assert!(err.ends_with("\x1b[2K"), "{err:?}");
    assert!(!err.contains("\x1b[?25l"), "{err:?}");
}

#[test]
fn an_interrupt_after_the_work_leaves_the_terminal_clean() {
    let (captured, out, err) = run(&["interrupt-after-work", "--text"], &[], true);
    assert_eq!(captured.status.signal(), Some(2), "{out:?} {err:?}");
    assert_eq!(out, "");
    assert!(err.contains("step two"), "a bar was drawn: {err:?}");
    assert!(err.ends_with("\x1b[2K"), "{err:?}");
}

/// A tool may outlive its terminal, as after a closed window when it handles
/// SIGHUP. What it writes there is lost, and nothing else changes.
#[test]
fn a_terminal_that_goes_away_under_a_bar_changes_nothing_else() {
    let terminal = rustix_openpty::openpty(None, None).unwrap();
    // The child gets its own copy of the user side. Keeping the controller out
    // of the child lets closing it here close the terminal.
    rustix::io::fcntl_setfd(&terminal.controller, rustix::io::FdFlags::CLOEXEC).unwrap();
    let mut child = command(TOOL)
        .env("TERM", "xterm")
        .args(["log-once-told", "--text"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(terminal.user)
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut ready = String::new();
    stdout.read_line(&mut ready).unwrap();
    assert_eq!(ready, "ready\n");

    drop(terminal.controller);
    child.stdin.take().unwrap().write_all(b"go\n").unwrap();

    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(0), "{status:?}");
    assert_eq!(rest, "told: true\n");
}
