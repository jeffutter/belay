//! The pseudo-terminal runner as a tool's test suite uses it.

use std::{
    process::Command,
    time::{Duration, Instant},
};

use belay_test::{Terminals, run_in_terminals};

const LIMIT: Duration = Duration::from_secs(10);

/// Runs `script` through the shell with `terminals`.
fn shell(script: &str, terminals: Terminals) -> Vec<u8> {
    let mut command = Command::new("sh");
    command.args(["-c", script]);
    let captured = run_in_terminals(command, terminals, LIMIT).unwrap();
    assert!(captured.status.success(), "{captured:?}");
    captured.stdout
}

#[test]
fn a_stream_is_a_terminal_only_when_the_caller_asked_for_one() {
    // What a tool asks when it chooses its format or refuses to read input.
    let script = "for fd in 0 1 2; do if test -t $fd; then printf y; else printf n; fi; done";
    let flags = |terminal| if terminal { 'y' } else { 'n' };
    for stdin in [false, true] {
        for stdout in [false, true] {
            let terminals = Terminals {
                stdin,
                stdout,
                stderr: false,
            };
            let expected: String = [flags(stdin), flags(stdout), flags(false)]
                .into_iter()
                .collect();
            assert_eq!(
                shell(script, terminals),
                expected.as_bytes(),
                "{terminals:?}"
            );
        }
    }
}

#[test]
fn a_reader_of_an_input_terminal_waits_for_the_timeout() {
    // Nothing writes to the terminal, so `cat` has no end to read.
    let mut command = Command::new("sh");
    command.args(["-c", "exec cat > /dev/null"]);
    let started = Instant::now();
    let error = run_in_terminals(
        command,
        Terminals {
            stdin: true,
            ..Terminals::default()
        },
        Duration::from_millis(300),
    )
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert!(started.elapsed() < LIMIT, "{:?}", started.elapsed());
}
