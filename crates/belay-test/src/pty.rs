//! Runs a command with a pseudo-terminal on the streams that ask for one.

use std::{
    fs::File,
    io::{self, Read},
    os::{fd::OwnedFd, unix::process::CommandExt},
    process::{Child, Command, ExitStatus, Output, Stdio},
    time::{Duration, Instant},
};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use rustix::process::{Pid, Signal, kill_process_group, setsid};
use rustix_openpty::{openpty, rustix::termios::Winsize};

/// Which streams of the child are terminals. An output stream that isn't one is
/// a pipe. Standard input that isn't one is `/dev/null`, so reading it gives the
/// end at once.
///
/// A terminal is 24 rows by 80 columns.
#[derive(Debug, Clone, Copy, Default)]
pub struct Terminals {
    pub stdin: bool,
    pub stdout: bool,
    pub stderr: bool,
}

/// How the child ended and what it wrote.
#[derive(Debug)]
pub struct Captured {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// So that [`assert_error`](crate::assert_error) and
/// [`assert_status`](crate::assert_status) take what was captured. They expect
/// a JSON error, which a command writes to a terminal stream only when something
/// asks for that format, such as `--json` or an agent marker.
impl From<Captured> for Output {
    fn from(captured: Captured) -> Self {
        Self {
            status: captured.status,
            stdout: captured.stdout,
            stderr: captured.stderr,
        }
    }
}

/// One output stream, read without blocking.
struct Stream {
    source: File,
    bytes: Vec<u8>,
    /// The pipe reached its end, so waiting on it would return at once.
    ended: bool,
    /// The user side of a terminal stream. It stays open while the stream is
    /// read, so the child's exit neither loses buffered output nor turns a read
    /// into an error. `None` for a pipe.
    user: Option<OwnedFd>,
}

impl Stream {
    fn new(source: OwnedFd, user: Option<OwnedFd>) -> io::Result<Self> {
        fcntl_setfl(&source, fcntl_getfl(&source)? | OFlags::NONBLOCK)?;
        Ok(Self {
            source: File::from(source),
            bytes: Vec::new(),
            ended: false,
            user,
        })
    }

    /// Reads at most one buffer. `false` means the stream has nothing to read
    /// now.
    fn read_some(&mut self, buffer: &mut [u8]) -> io::Result<bool> {
        match self.source.read(buffer) {
            Ok(0) => {
                self.ended = true;
                Ok(false)
            }
            Ok(count) => {
                self.bytes.extend_from_slice(&buffer[..count]);
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(false),
            // Not known to be empty, so the caller must look again.
            Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(true),
            Err(error) => Err(error),
        }
    }

    /// What the child wrote. A terminal turns each newline into a carriage
    /// return and a newline, so carriage returns are dropped there.
    fn into_bytes(mut self) -> Vec<u8> {
        if self.user.is_some() {
            self.bytes.retain(|&byte| byte != b'\r');
        }
        self.bytes
    }
}

/// The size of each terminal. A new one has none, which a program may take for
/// a window too narrow to draw in.
const WINDOW: Winsize = Winsize {
    ws_row: 24,
    ws_col: 80,
    ws_xpixel: 0,
    ws_ypixel: 0,
};

/// A new terminal: the stream that reads it and the handle to give the child.
///
/// # Panics
///
/// When no pseudo-terminal can be opened. A pipe in its place would make every
/// terminal check meaningless.
fn terminal() -> io::Result<(Stream, Stdio)> {
    let pty = openpty(None, Some(&WINDOW))
        .unwrap_or_else(|error| panic!("cannot open a pseudo-terminal: {error}"));
    let child_side = Stdio::from(pty.user.try_clone()?);
    Ok((Stream::new(pty.controller, Some(pty.user))?, child_side))
}

/// Runs `command` with a pseudo-terminal on each stream `terminals` asks for,
/// until it exits and everything it wrote has been read. A child that takes
/// longer than `timeout` is killed, together with the processes of its group,
/// and the error has the kind [`io::ErrorKind::TimedOut`].
///
/// The child leads a session of its own, which starts without a controlling
/// terminal:
///
/// * It cannot reach the terminal that runs the tests. Opening `/dev/tty` fails,
///   also when a stream of the child is a pseudo-terminal. A program that opens
///   such a pseudo-terminal by its name, as bash does for one on standard input,
///   makes it the controlling terminal, and `/dev/tty` is then that one.
/// * Ctrl-C at that terminal does not reach it. A child that is still running
///   when the tests are interrupted stays until it ends by itself.
/// * The timeout kills the child's process group only. A process that moved to
///   another group, as each job of a shell with job control does, or to another
///   session, as a daemon does, is left running.
///
/// Nothing is written to an input terminal, so a command that reads one waits
/// for `timeout`. What the command writes to its input terminal, as through
/// `>&0`, is read and discarded: [`Captured`] holds standard output and standard
/// error only. What a terminal stream holds has each carriage return removed,
/// which the terminal itself adds to every newline.
///
/// # Panics
///
/// When no pseudo-terminal can be opened. A pipe in its place would make every
/// terminal check meaningless.
pub fn run_in_terminals(
    mut command: Command,
    terminals: Terminals,
    timeout: Duration,
) -> io::Result<Captured> {
    let input = if terminals.stdin {
        let (stream, child_side) = terminal()?;
        command.stdin(child_side);
        Some(stream)
    } else {
        command.stdin(Stdio::null());
        None
    };
    let stdout = if terminals.stdout {
        let (stream, child_side) = terminal()?;
        command.stdout(child_side);
        Some(stream)
    } else {
        command.stdout(Stdio::piped());
        None
    };
    let stderr = if terminals.stderr {
        let (stream, child_side) = terminal()?;
        command.stderr(child_side);
        Some(stream)
    } else {
        command.stderr(Stdio::piped());
        None
    };

    // A group to kill as a whole. A group alone would be a background job of
    // the caller's terminal, and reading that terminal would stop the child
    // until the timeout; a new session has no terminal to read.
    // SAFETY: between fork and exec the closure only makes one system call,
    // which allocates nothing and takes no lock.
    unsafe {
        command.pre_exec(|| {
            // Fails only for a child that already leads a process group, as the
            // caller can ask of `command`. That group is then the one killed.
            let _ = setsid();
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    let outcome = collect(&mut child, input, stdout, stderr, timeout);
    if outcome.is_err() {
        // The group is the child's own, named by its process ID, which no
        // other process gets while the group has a member. Each call fails only
        // when there is nothing left to kill.
        let _ = kill_process_group(Pid::from_child(&child), Signal::KILL);
        let _ = child.kill();
        let _ = child.wait();
    }
    outcome
}

/// Reads both output streams and the input terminal while polling the child, so
/// that a full buffer never blocks it. `input` is `None` when standard input is
/// not a terminal. `stdout` and `stderr` are `None` for the pipes of `child`.
fn collect(
    child: &mut Child,
    mut input: Option<Stream>,
    stdout: Option<Stream>,
    stderr: Option<Stream>,
    timeout: Duration,
) -> io::Result<Captured> {
    let pipe = |end: Option<OwnedFd>| {
        let end = end.ok_or_else(|| io::Error::other("the child has no pipe"))?;
        Stream::new(end, None)
    };
    let mut stdout = match stdout {
        Some(stream) => stream,
        None => pipe(child.stdout.take().map(OwnedFd::from))?,
    };
    let mut stderr = match stderr {
        Some(stream) => stream,
        None => pipe(child.stderr.take().map(OwnedFd::from))?,
    };

    // `None` for a timeout past what the clock can count, such as
    // `Duration::MAX`: there is no limit then.
    let deadline = Instant::now().checked_add(timeout);
    let mut buffer = vec![0; 64 * 1024];
    loop {
        // Asked before reading: only a child that had already exited cannot
        // write more after the streams are found empty.
        let exited = child.try_wait()?;
        let read_stdout = stdout.read_some(&mut buffer)?;
        let read_stderr = stderr.read_some(&mut buffer)?;
        let mut read_input = false;
        if let Some(input) = &mut input {
            read_input = input.read_some(&mut buffer)?;
            input.bytes.clear();
        }
        if !read_stdout && !read_stderr {
            if let Some(status) = exited {
                return Ok(Captured {
                    status,
                    stdout: stdout.into_bytes(),
                    stderr: stderr.into_bytes(),
                });
            }
            if !read_input {
                let streams = [Some(&stdout), Some(&stderr), input.as_ref()];
                wait_readable(&streams.into_iter().flatten().collect::<Vec<_>>())?;
            }
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("the command did not finish within {timeout:?}"),
            ));
        }
    }
}

/// Waits until one of the streams can be read, for at most 5ms. The child's
/// exit cannot be waited on this way, so the caller looks at it again after.
/// Sleeping the whole interval instead would cap a terminal, whose buffer holds
/// a few kilobytes, at that much per interval.
fn wait_readable(streams: &[&Stream]) -> io::Result<()> {
    let mut fds: Vec<_> = streams
        .iter()
        .filter(|stream| !stream.ended)
        .map(|stream| PollFd::new(&stream.source, PollFlags::IN))
        .collect();
    let timeout = Timespec {
        tv_sec: 0,
        tv_nsec: 5_000_000,
    };
    match poll(&mut fds, Some(&timeout)) {
        Ok(_) => Ok(()),
        Err(rustix::io::Errno::INTR) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Duration = Duration::from_secs(10);

    /// Every choice of which streams are terminals.
    fn every_choice() -> impl Iterator<Item = Terminals> {
        [false, true].into_iter().flat_map(|stdin| {
            [false, true].into_iter().flat_map(move |stdout| {
                [false, true].into_iter().map(move |stderr| Terminals {
                    stdin,
                    stdout,
                    stderr,
                })
            })
        })
    }

    fn shell(script: &str, terminals: Terminals) -> Captured {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        run_in_terminals(command, terminals, LIMIT).unwrap()
    }

    #[test]
    fn each_choice_makes_that_stream_alone_a_terminal() {
        let script = "for fd in 0 1 2; do if test -t $fd; then printf y; else printf n; fi; done";
        for terminals in every_choice() {
            let captured = shell(script, terminals);
            let flag = |is_terminal| if is_terminal { 'y' } else { 'n' };
            let expected = format!(
                "{}{}{}",
                flag(terminals.stdin),
                flag(terminals.stdout),
                flag(terminals.stderr)
            );
            assert!(captured.status.success(), "{terminals:?}");
            assert_eq!(captured.stdout, expected.as_bytes(), "{terminals:?}");
            assert_eq!(captured.stderr, b"", "{terminals:?}");
        }
    }

    #[test]
    fn an_input_terminal_keeps_a_reader_until_the_timeout() {
        // Standard input is `/dev/null` unless it is a terminal, so `cat` there
        // reads the end at once. Nothing is ever written to the terminal.
        for stdin in [false, true] {
            let terminals = Terminals {
                stdin,
                ..Terminals::default()
            };
            let mut command = Command::new("sh");
            command.args(["-c", "exec cat > /dev/null"]);
            let outcome = run_in_terminals(command, terminals, Duration::from_millis(500));
            assert_eq!(outcome.is_err(), stdin, "{terminals:?}");
        }
    }

    #[test]
    fn large_output_on_both_streams_arrives_whole() {
        let script = "head -c 1048576 /dev/zero | tr '\\0' o & \
                      head -c 1048576 /dev/zero | tr '\\0' e >&2; wait";
        for terminals in every_choice() {
            let captured = shell(script, terminals);
            assert!(captured.status.success(), "{terminals:?}");
            for (bytes, expected) in [(&captured.stdout, b'o'), (&captured.stderr, b'e')] {
                assert_eq!(bytes.len(), 1 << 20, "{terminals:?}");
                assert!(bytes.iter().all(|&byte| byte == expected), "{terminals:?}");
            }
        }
    }

    #[test]
    fn carriage_returns_are_dropped_from_terminal_streams_only() {
        let script = "printf 'a\\r\\nb\\n'; printf 'c\\r\\nd\\n' >&2";
        let captured = shell(
            script,
            Terminals {
                stdout: true,
                ..Terminals::default()
            },
        );
        assert_eq!(captured.stdout, b"a\nb\n");
        assert_eq!(captured.stderr, b"c\r\nd\n");
    }

    #[test]
    fn the_exit_status_is_returned() {
        let captured = shell("exit 3", Terminals::default());
        assert_eq!(captured.status.code(), Some(3));
    }

    #[test]
    fn a_timeout_ends_the_child() {
        // A child that is silent, and one that never stops writing.
        for script in ["exec sleep 5", "exec cat /dev/zero"] {
            for terminals in every_choice() {
                let mut command = Command::new("sh");
                command.args(["-c", script]);
                let started = Instant::now();
                let error =
                    run_in_terminals(command, terminals, Duration::from_millis(100)).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{script}");
                assert!(started.elapsed() < Duration::from_secs(4), "{script}");
            }
        }
    }

    /// A terminal holds a few kilobytes, so a child that writes to the one on
    /// its standard input blocks unless that is read too.
    #[test]
    fn output_to_the_input_terminal_is_drained_and_left_out() {
        let terminals = Terminals {
            stdin: true,
            ..Terminals::default()
        };
        let captured = shell("head -c 200000 /dev/zero >&0; printf done", terminals);
        assert!(captured.status.success());
        assert_eq!(captured.stdout, b"done");
        assert_eq!(captured.stderr, b"");
    }

    #[test]
    fn a_timeout_ends_what_the_child_started() {
        let directory = tempfile::tempdir().unwrap();
        let fifo = directory.path().join("alive");
        assert!(
            Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        // Reading a FIFO ends once every process that writes to it has ended.
        // A zombie holds no descriptor, so this needs no look at processes.
        let (sender, ended) = std::sync::mpsc::channel();
        let reader = fifo.clone();
        std::thread::spawn(move || sender.send(std::fs::read(reader)));

        let mut command = Command::new("sh");
        command
            .args(["-c", "exec 3> \"$1\"; sleep 60 & wait", "sh"])
            .arg(&fifo);
        let error =
            run_in_terminals(command, Terminals::default(), Duration::from_secs(1)).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        let written = ended.recv_timeout(LIMIT).expect("a grandchild is alive");
        assert_eq!(written.unwrap(), b"");
    }

    /// Otherwise a command that opens `/dev/tty` would reach the terminal of
    /// whoever started the test. `dd` opens nothing else, so it gets no
    /// terminal of its own. This can only fail when the tests are run from a
    /// terminal.
    #[test]
    fn the_child_has_no_controlling_terminal() {
        for terminals in every_choice() {
            let mut command = Command::new("dd");
            command.args(["if=/dev/tty", "of=/dev/null", "count=0"]);
            let captured = run_in_terminals(command, terminals, LIMIT).unwrap();
            assert!(!captured.status.success(), "{terminals:?}");
        }
    }

    #[test]
    fn a_timeout_too_long_to_count_is_no_limit() {
        let mut command = Command::new("sh");
        command.args(["-c", "exit 0"]);
        let captured = run_in_terminals(command, Terminals::default(), Duration::MAX).unwrap();
        assert!(captured.status.success());
    }

    #[test]
    fn a_terminal_has_the_size_of_a_usual_window() {
        let terminals = Terminals {
            stdin: true,
            stdout: true,
            stderr: true,
        };
        let script = "stty size <&0; stty size <&1; stty size <&2";
        let captured = shell(script, terminals);
        assert_eq!(captured.stdout, b"24 80\n24 80\n24 80\n");
    }

    #[test]
    fn what_was_captured_is_an_output() {
        let captured = shell("printf out; printf err >&2; exit 3", Terminals::default());
        let output = std::process::Output::from(captured);
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(output.stdout, b"out");
        assert_eq!(output.stderr, b"err");
    }
}
