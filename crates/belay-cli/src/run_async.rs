//! The runner for a command that waits, and the errors of the process adapter.

use std::future::{Future, pending};
use std::io;
use std::pin::pin;

use belay_core::{Categorize, Category};
use thiserror::Error;
use tokio::runtime::Builder;
use tokio::signal::unix::{SignalKind, signal};

use crate::signals::{self, Hold};

/// A failure of the work every command line tool does around its commands.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CliError {
    #[error("cannot read the current directory")]
    Cwd(#[source] io::Error),
    #[error("cannot start the async runtime")]
    Runtime(#[source] io::Error),
    #[error("cannot write the output")]
    Output(#[source] io::Error),
    #[error("cannot serialize the result")]
    Serialize(#[source] serde_json::Error),
}

impl Categorize for CliError {
    fn category(&self) -> Category {
        match self {
            Self::Cwd(_) | Self::Runtime(_) | Self::Output(_) => Category::Storage,
            Self::Serialize(_) => Category::Failure,
        }
    }
}

/// Runs a command that waits, on a runtime with one thread, until it finishes
/// or the process receives SIGINT. A server does not use this: it builds its
/// own runtime and stops on [`shutdown_signal`](crate::shutdown_signal). While
/// a server holds that future, the signals are the server's and a call goes on,
/// so the server has to end one that does not finish by itself.
///
/// On SIGINT while `f` runs, `f` is dropped, then the runtime, and then the
/// process ends by the signal, so this does not return. A progress bar is
/// removed first. The signal is seen when `f` yields. One that arrives during
/// the last poll also cancels, and the output of `f` is dropped. Dropping the
/// runtime waits for its blocking threads, such as the one behind a
/// `tokio::io::stdin` that is being read.
///
/// A second SIGINT ends the process by the signal at once, with nothing more
/// dropped, and a progress bar may stay on screen. It is the way out when `f`
/// does not yield or the blocking work does not end. Prefer not to block in
/// `f` at all.
///
/// Once `f` has finished, and after this returns, the first SIGINT ends the
/// process by the signal, after removing a bar. This holds until the next call,
/// also in a process that started with SIGINT ignored, and also when the caller
/// later adds its own handler through tokio or `signal-hook`. A call does not
/// react to SIGTERM, which keeps its default action unless a server holds it.
///
/// With calls on several threads and no server, SIGINT cancels each one that is running, and
/// the process ends when each has dropped its `f` and its runtime. A call from
/// the blocking work of another call makes the two wait for each other, until a
/// second SIGINT.
///
/// # Errors
///
/// [`CliError::Runtime`] when the runtime or the signal handling cannot be set
/// up.
///
/// # Panics
///
/// When called from inside a runtime.
pub fn run_async<F: Future>(f: F) -> Result<F::Output, CliError> {
    let runtime = Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(CliError::Runtime)?;
    // `None` means interrupted. `f` lives in this block, so it is dropped while
    // the runtime still exists.
    let ended = runtime.block_on(async {
        // Taken before `f`, so that `f` is dropped first, also in a panic.
        let hold = Hold::run().map_err(CliError::Runtime)?;
        // Registered before `f` first runs, so no signal `f` provokes is lost.
        let mut interrupt = signal(SignalKind::interrupt()).map_err(CliError::Runtime)?;
        let f = pin!(f);
        // Another run may already be on its way out.
        let output = if hold.stopping() {
            None
        } else {
            let interrupted = async {
                // A SIGINT that is a server's is not this run's to act on.
                while interrupt.recv().await.is_some() {
                    if hold.interrupted() {
                        return;
                    }
                }
                pending::<()>().await
            };
            tokio::select! {
                biased;
                () = interrupted => None,
                output = f => Some(output),
            }
        };
        Ok((output, hold))
    });
    let (output, hold) = ended?;
    match output {
        // The hold is released before the runtime is dropped, which may take a
        // long time, so that SIGINT ends that wait.
        Some(output) => {
            if !hold.finish() {
                drop(runtime);
                return Ok(output);
            }
            // The signal arrived during the last poll.
            drop(output);
            drop(runtime);
        }
        None => {
            // Kept over the drop, so that the other runs wait for it.
            drop(runtime);
            hold.stopped();
        }
    }
    signals::end_once_released()
}
