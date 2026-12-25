//! SIGINT to a command that waits and to one that has finished waiting, and
//! the stop signals of a server.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use common::{TOOL, command};

#[test]
fn an_interrupt_drops_the_command_and_ends_the_process_by_the_signal() {
    interrupt_a_hang(&["hang"]);
}

#[test]
fn an_interrupt_in_a_later_run_still_drops_the_command() {
    interrupt_a_hang(&["hang", "--after-a-run"]);
}

#[test]
fn an_interrupt_after_the_run_ends_a_process_blocked_on_its_output() {
    let mut child = spawn(&["big-after-wait"]);
    // Output means the run has returned. The result is larger than a pipe
    // holds, so with nothing more read the write stays blocked. The pipe stays
    // open, so a broken pipe cannot end the write.
    let mut start = [0; 16];
    child
        .stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut start)
        .unwrap();

    let status = interrupt(&mut child);
    assert_eq!(status.signal(), Some(2), "{status:?}");
}

const INT: i32 = 2;
const TERM: i32 = 15;

#[test]
fn an_interrupt_during_the_last_poll_cancels_the_command() {
    let mut child = Tool::start(&["block-in-poll"]);
    child.expect("ready");
    send(&child.child, INT);
    child.write_line();

    let status = wait(&mut child.child);
    assert_eq!(status.signal(), Some(INT), "{status:?}");
    assert_eq!(child.rest_of_stdout(), "", "no result is printed");
}

#[test]
fn a_second_interrupt_ends_a_command_that_never_yields() {
    let mut child = Tool::start(&["block-in-poll"]);
    child.expect("ready");

    let status = interrupt_until_it_ends(&mut child.child);
    assert_eq!(status.signal(), Some(INT), "{status:?}");
    assert_eq!(child.rest_of_stdout(), "");
}

#[test]
fn a_cancelled_command_waits_for_its_blocking_work() {
    let mut child = Tool::start(&["hang-over-blocking-work"]);
    child.expect("ready");
    send(&child.child, INT);
    child.expect_dropped();
    assert!(child.child.try_wait().unwrap().is_none());
    child.write_line();

    let status = wait(&mut child.child);
    assert_eq!(status.signal(), Some(INT), "{status:?}");
}

#[test]
fn a_second_interrupt_ends_a_command_waiting_for_its_blocking_work() {
    let mut child = Tool::start(&["hang-over-blocking-work"]);
    child.expect("ready");
    send(&child.child, INT);
    child.expect_dropped();
    send(&child.child, INT);

    let status = wait(&mut child.child);
    assert_eq!(status.signal(), Some(INT), "{status:?}");
}

#[test]
fn an_interrupted_run_waits_for_the_other_runs_to_drop_their_work() {
    let mut child = Tool::start(&["hang-twice"]);
    child.expect("ready");
    child.expect("ready");
    send(&child.child, INT);

    let status = wait(&mut child.child);
    assert_eq!(status.signal(), Some(INT), "{status:?}");
    let mut stderr = String::new();
    child.stderr.read_to_string(&mut stderr).unwrap();
    assert!(stderr.contains("slowly dropped"), "{stderr:?}");
}

#[test]
fn a_server_stops_on_either_signal_after_an_earlier_run() {
    for signal in [INT, TERM] {
        let mut child = Tool::start(&["serve"]);
        child.expect("ready");
        send(&child.child, signal);
        child.expect("stopped");
        child.write_line();

        let status = wait(&mut child.child);
        assert_eq!(status.code(), Some(0), "{signal}: {status:?}");
    }
}

#[test]
fn a_second_signal_ends_a_slow_shutdown() {
    for first in [INT, TERM] {
        for second in [INT, TERM] {
            let mut child = Tool::start(&["serve"]);
            child.expect("ready");
            send(&child.child, first);
            child.expect("stopped");
            send(&child.child, second);

            let status = wait(&mut child.child);
            assert_eq!(status.signal(), Some(second), "{first}: {status:?}");
        }
    }
}

#[test]
fn a_shutdown_future_that_is_given_up_leaves_the_signals_their_default() {
    for signal in [INT, TERM] {
        let mut child = Tool::start(&["serve", "--give-up"]);
        child.expect("stopped");
        send(&child.child, signal);

        let status = wait(&mut child.child);
        assert_eq!(status.signal(), Some(signal), "{status:?}");
    }
}

#[test]
fn a_server_shuts_down_to_the_end_while_a_run_is_active() {
    for signal in [INT, TERM] {
        let mut child = Tool::start(&["serve", "--beside-a-run"]);
        child.expect("ready");
        send(&child.child, signal);
        child.expect("stopped");
        // The shutdown takes until this line arrives.
        child.write_line();

        let status = wait(&mut child.child);
        assert_eq!(status.code(), Some(0), "{signal}: {status:?}");
    }
}

#[test]
fn a_second_signal_ends_a_shutdown_beside_a_run() {
    for second in [INT, TERM] {
        let mut child = Tool::start(&["serve", "--beside-a-run"]);
        child.expect("ready");
        send(&child.child, INT);
        child.expect("stopped");
        send(&child.child, second);

        let status = wait(&mut child.child);
        assert_eq!(status.signal(), Some(second), "{status:?}");
    }
}

#[test]
fn sigterm_ends_a_run_that_follows_a_server() {
    for first in [INT, TERM] {
        let mut child = Tool::start(&["serve", "--then-hang"]);
        child.expect("ready");
        send(&child.child, first);
        child.expect("stopped");
        child.write_line();
        child.expect("hanging");
        send(&child.child, TERM);

        let status = wait(&mut child.child);
        assert_eq!(status.signal(), Some(TERM), "{first}: {status:?}");
    }
}

/// A running test tool that says on its output how far it is.
struct Tool {
    child: Child,
    stdout: BufReader<ChildStdout>,
    stderr: BufReader<ChildStderr>,
}

impl Tool {
    fn start(args: &[&str]) -> Self {
        let mut child = command(TOOL)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let stderr = BufReader::new(child.stderr.take().unwrap());
        Self {
            child,
            stdout,
            stderr,
        }
    }

    fn expect(&mut self, line: &str) {
        let mut read = String::new();
        self.stdout.read_line(&mut read).unwrap();
        assert_eq!(read, format!("{line}\n"));
    }

    fn expect_dropped(&mut self) {
        let mut read = String::new();
        self.stderr.read_line(&mut read).unwrap();
        assert_eq!(read, "dropped\n");
    }

    fn write_line(&mut self) {
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"go\n")
            .unwrap();
    }

    fn rest_of_stdout(&mut self) -> String {
        let mut rest = String::new();
        self.stdout.read_to_string(&mut rest).unwrap();
        rest
    }
}

/// Interrupts a command that never finishes, once it says it is waiting.
fn interrupt_a_hang(args: &[&str]) {
    let mut child = spawn(args);
    let mut ready = String::new();
    BufReader::new(child.stdout.as_mut().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(ready, "ready\n");

    let status = interrupt(&mut child);
    assert_eq!(status.signal(), Some(2), "{status:?}");
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    assert!(stderr.contains("dropped"), "{stderr:?}");
}

fn spawn(args: &[&str]) -> Child {
    command(TOOL)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Sends SIGINT to `child` and returns how it ended, which it must do soon.
fn interrupt(child: &mut Child) -> ExitStatus {
    send(child, INT);
    wait(child)
}

fn send(child: &Child, signal: i32) {
    // `kill` is a shell builtin, so this needs no program besides the shell.
    let kill = Command::new("sh")
        .args(["-c", &format!("kill -{signal} {}", child.id())])
        .status()
        .unwrap();
    assert!(kill.success());
}

/// How `child` ended, which it must do soon.
fn wait(child: &mut Child) -> ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the signal did not end the process");
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Sends SIGINT again and again, because nothing shows that the first has
/// arrived, and two that are pending together count as one.
fn interrupt_until_it_ends(child: &mut Child) -> ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        send(child, INT);
        thread::sleep(Duration::from_millis(50));
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("no interrupt ended the process");
        }
    }
}
