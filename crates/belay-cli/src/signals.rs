//! What SIGINT and SIGTERM do in a process that uses the runner for a command
//! that waits, or the shutdown future of a server.
//!
//! A server holds SIGINT and SIGTERM off with its shutdown future, and a run
//! holds off SIGINT only. While a server holds them, the signals are its own:
//! no run reacts to one.
//!
//! | State | First signal | A second |
//! |---|---|---|
//! | Before the first run or shutdown future | What the process had before | The same |
//! | A run, its future yielding | SIGINT drops the future and the runtime, then ends the process | Ends it at once |
//! | A run, its future blocked inside a poll | SIGINT is recorded, and cancels when the poll returns, also the last one | Ends it at once |
//! | A cancelled run, waiting for blocking work | (was the first) | Ends it at once |
//! | A run whose work finished, waiting for blocking work | SIGINT removes the bar and ends the process | Ends it at once |
//! | After the run returned | The same | Ends it at once |
//! | Several runs at once | SIGINT cancels all, and ends the process when each has dropped its work | Ends it at once |
//! | A server holding its shutdown future, with or without runs | SIGINT or SIGTERM completes the future, and runs go on | SIGINT or SIGTERM ends it at once |
//! | A shutdown future dropped before it completed, no run | SIGINT or SIGTERM ends the process | |
//! | A shutdown future dropped before it completed, beside a run | SIGINT cancels the run, SIGTERM ends the process | Ends it at once |
//!
//! "Ends the process" is always by the signal, as its default action does.
//! SIGTERM keeps that action unless a server holds its shutdown future or is
//! shutting down.
//!
//! The record of a signal is cleared when a hold is taken and no other is left,
//! because the signal has then been dealt with: a server that returned from its
//! shutdown may start over. The exception is a run that was interrupted, which
//! ends the process. Its record stays, so a run or server that starts in the
//! meantime is stopped at once.
//!
//! The handlers are registered once, through `signal-hook`, and never removed:
//! tokio never removes its own, so without them a signal would do nothing once
//! nothing was left to receive it. They only update one atomic and call
//! [`emulate_default_handler`], both of which a signal handler may do. Removing
//! a bar is neither, so when a bar may be on screen a thread does it.
//!
//! One case is left: a run that is called from the blocking work of another is
//! counted as one more run, so once interrupted it waits for the outer one,
//! which waits for it. A second SIGINT ends that.

use std::io;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use signal_hook::low_level::emulate_default_handler;

use crate::progress;

/// A signal arrived that was held off, so the next one is not.
const STOPPING: u8 = 1;
/// Nothing holds SIGINT off.
const INT_FATAL: u8 = 2;
/// Nothing holds SIGTERM off. Only a server does, so this also says that no
/// server does, and it is accurate whenever `STOPPING` is clear.
const TERM_FATAL: u8 = 4;
/// A thread removes the bars before a SIGINT that nothing holds off ends the
/// process.
const WATCHED: u8 = 8;
/// Such a SIGINT has arrived.
const END: u8 = 16;
/// A SIGINT arrived while no server held the signals, so it is for the runs.
const INTERRUPTED: u8 = 32;

/// All that a signal handler reads and writes.
static STATE: AtomicU8 = AtomicU8::new(0);

/// How long the end of the process waits for the bars to be removed. A write
/// that blocks on a pipe nobody reads holds the display for as long as it takes.
const CLEAR_LIMIT: Duration = Duration::from_millis(500);

/// Who holds the signals off, and which handlers exist.
struct Holds {
    /// The runs, which hold SIGINT off.
    runs: usize,
    /// The shutdown futures, which hold SIGINT and SIGTERM off.
    servers: usize,
    /// A run was interrupted, so the process is on its way out.
    ending: bool,
    sigint_handled: bool,
    sigterm_handled: bool,
}

impl Holds {
    /// Registers what the taker of a hold needs and nothing has registered yet.
    fn register(&mut self, server: bool) -> io::Result<()> {
        if !self.sigint_handled {
            handle(SIGINT)?;
            self.sigint_handled = true;
        }
        if server && !self.sigterm_handled {
            handle(SIGTERM)?;
            self.sigterm_handled = true;
        }
        // Only a command that waits removes a bar: a server ends at once on a
        // signal nothing holds off.
        if !server && STATE.load(Ordering::SeqCst) & WATCHED == 0 && progress::shown() {
            watch()?;
        }
        Ok(())
    }
}

static HOLDS: Mutex<Holds> = Mutex::new(Holds {
    runs: 0,
    servers: 0,
    ending: false,
    sigint_handled: false,
    sigterm_handled: false,
});

/// Notified when a hold is released.
static RELEASED: Condvar = Condvar::new();

fn holds() -> MutexGuard<'static, Holds> {
    // Nothing panics while the lock is held.
    HOLDS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// While one of these exists, the first signal of its kind does not end the
/// process. Dropping it gives the signals back their default action.
pub(crate) struct Hold {
    server: bool,
}

impl Hold {
    /// Holds SIGINT off for a command that waits.
    pub(crate) fn run() -> io::Result<Self> {
        Self::take(false)
    }

    /// Holds SIGINT and SIGTERM off for a server.
    pub(crate) fn server() -> io::Result<Self> {
        Self::take(true)
    }

    fn take(server: bool) -> io::Result<Self> {
        let mut holds = holds();
        let mut cleared = INT_FATAL;
        // With no hold left, an earlier signal has been dealt with.
        if holds.runs + holds.servers == 0 && !holds.ending {
            cleared |= STOPPING | INTERRUPTED;
        }
        if server {
            cleared |= TERM_FATAL;
        } else if holds.servers == 0 {
            // A server that completed its shutdown left this unset.
            STATE.fetch_or(TERM_FATAL, Ordering::SeqCst);
        }
        STATE.fetch_and(!cleared, Ordering::SeqCst);
        let registered = holds.register(server);
        if server {
            holds.servers += 1;
        } else {
            holds.runs += 1;
        }
        drop(holds);
        let hold = Self { server };
        // After a failure the hold is dropped, which restores the defaults.
        registered.map(|()| hold)
    }

    /// Whether a signal has arrived that this hold kept from ending the
    /// process and that it has to act on: any for a server, and for a run a
    /// SIGINT that was not a server's.
    pub(crate) fn stopping(&self) -> bool {
        self.concerns(STATE.load(Ordering::SeqCst))
    }

    /// Whether a run whose SIGINT receiver woke is to stop. Unlike
    /// [`stopping`](Self::stopping) it also says so when the handler here has
    /// not run yet, as it may not have when a tool registered with tokio first.
    pub(crate) fn interrupted(&self) -> bool {
        let state = STATE.load(Ordering::SeqCst);
        state & STOPPING == 0 || self.concerns(state)
    }

    fn concerns(&self, state: u8) -> bool {
        let bit = if self.server { STOPPING } else { INTERRUPTED };
        state & bit != 0
    }

    /// Releases a hold whose work finished by itself, and returns whether a
    /// signal it has to act on arrived first. One that arrives later ends the
    /// process.
    pub(crate) fn finish(self) -> bool {
        let stopping = self.release(true);
        std::mem::forget(self);
        stopping
    }

    /// Releases a hold whose work a signal stopped. This leaves the signals as
    /// they are: the next one ends the process because it is the second, and a
    /// handler that has yet to see the first must not take it for that.
    pub(crate) fn stopped(self) {
        self.release(false);
        std::mem::forget(self);
    }

    fn release(&self, finished: bool) -> bool {
        let mut holds = holds();
        if self.server {
            holds.servers -= 1;
        } else {
            holds.runs -= 1;
        }
        let mut fatal = 0;
        if finished && holds.runs + holds.servers == 0 {
            fatal |= INT_FATAL;
        }
        if finished && holds.servers == 0 {
            fatal |= TERM_FATAL;
        }
        // One operation, so a signal is either seen here or sees the default.
        let stopping = self.concerns(STATE.fetch_or(fatal, Ordering::SeqCst));
        if !self.server && (stopping || !finished) {
            holds.ending = true;
        }
        RELEASED.notify_all();
        stopping
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.release(true);
    }
}

/// Ends an interrupted process once no run is still dropping its work.
pub(crate) fn end_once_released() -> ! {
    let mut holds = holds();
    while holds.runs > 0 {
        holds = RELEASED.wait(holds).unwrap_or_else(PoisonError::into_inner);
    }
    drop(holds);
    end_by_interrupt()
}

/// Removes the bars and ends the process by SIGINT.
fn end_by_interrupt() -> ! {
    // A thread of its own, so that a display that cannot be had does not keep
    // the process alive. Should it not start, the bar stays.
    let started = thread::Builder::new().spawn(|| progress::clear_live_then(|| die(SIGINT)));
    if started.is_ok() {
        thread::sleep(CLEAR_LIMIT);
    }
    die(SIGINT)
}

fn die(signal: i32) -> ! {
    let _ = emulate_default_handler(signal);
    // The default action of SIGINT and SIGTERM ends the process before this.
    std::process::abort()
}

/// Registers what `signal` does, for the rest of the process.
fn handle(signal: i32) -> io::Result<()> {
    let action = move || {
        let fatal = if signal == SIGINT {
            INT_FATAL
        } else {
            TERM_FATAL
        };
        let before = record(signal);
        if before & STOPPING != 0 {
            let _ = emulate_default_handler(signal);
        } else if before & fatal != 0 {
            if signal == SIGINT && before & WATCHED != 0 {
                STATE.fetch_or(END, Ordering::SeqCst);
            } else {
                let _ = emulate_default_handler(signal);
            }
        }
    };
    // SAFETY: the action uses a lock-free atomic and `emulate_default_handler`, which
    // are async-signal-safe, and does not allocate, lock or panic.
    unsafe { signal_hook::low_level::register(signal, action) }.map(drop)
}

/// Records `signal` and, in the same atomic operation, whose it is. Returns the
/// state before. A loop rather than `fetch_update`, whose replacement is newer
/// than the oldest Rust this builds with.
fn record(signal: i32) -> u8 {
    let mut state = STATE.load(Ordering::SeqCst);
    loop {
        let for_runs = signal == SIGINT && state & TERM_FATAL != 0;
        let new = state | STOPPING | if for_runs { INTERRUPTED } else { 0 };
        match STATE.compare_exchange_weak(state, new, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(before) => return before,
            Err(current) => state = current,
        }
    }
}

/// Starts the thread that ends the process on a SIGINT nothing holds off, after
/// it has removed the bars. Called once the handler of SIGINT is registered, so
/// that the handler has run when the thread wakes.
fn watch() -> io::Result<()> {
    let mut signals = Signals::new([SIGINT])?;
    thread::Builder::new().spawn(move || {
        for _ in signals.forever() {
            if STATE.load(Ordering::SeqCst) & END != 0 {
                end_by_interrupt();
            }
        }
    })?;
    STATE.fetch_or(WATCHED, Ordering::SeqCst);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// An interrupted run leaves the process on its way out, and a record of
    /// the signal that lasts for the rest of it, so the test has a process of
    /// its own.
    #[test]
    fn a_run_that_starts_after_an_interrupted_one_is_interrupted_too() {
        const NAME: &str =
            "signals::tests::a_run_that_starts_after_an_interrupted_one_is_interrupted_too";
        #[allow(clippy::disallowed_methods, reason = "the test runs itself")]
        let child = std::env::var_os("BELAY_TEST_CHILD").is_some();
        if !child {
            #[allow(clippy::disallowed_methods, reason = "the test runs itself")]
            let status = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env("BELAY_TEST_CHILD", "1")
                .status()
                .unwrap();
            assert!(status.success(), "{status:?}");
            return;
        }
        let run = Hold::run().unwrap();
        signal_hook::low_level::raise(SIGINT).unwrap();
        assert!(run.stopping());
        run.stopped();

        let later = Hold::run().unwrap();
        assert!(later.stopping(), "the record of the signal is gone");
    }
}
