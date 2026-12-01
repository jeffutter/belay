//! SIGINT to a command that waits, and to one that has finished waiting.

mod common;

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, ExitStatus, Stdio};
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
    // `kill` is a shell builtin, so this needs no program besides the shell.
    let kill = Command::new("sh")
        .args(["-c", &format!("kill -INT {}", child.id())])
        .status()
        .unwrap();
    assert!(kill.success());

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the interrupt did not end the process");
        }
        thread::sleep(Duration::from_millis(10));
    }
}
