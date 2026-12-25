//! The stop signals of a server.

use std::future::Future;

use tokio::signal::unix::{SignalKind, signal};

use crate::CliError;
use crate::signals::Hold;

/// Starts catching SIGINT and SIGTERM, and returns a future that completes when
/// either arrives. A signal that arrives before the future is first polled is
/// not lost.
///
/// A second SIGINT or SIGTERM ends the process by that signal at once, so a
/// shutdown that is slow or stuck can still be stopped, though it then leaves
/// its discovery socket behind. A future that is dropped before it completes
/// gives both signals back their default action. An earlier
/// [`run_async`](crate::run_async) changes none of this.
///
/// While the future is held, the signals are the server's: a `run_async` in the
/// same process, on any thread, goes on, and the server has to end one that
/// does not finish by itself.
///
/// A server calls this in its own runtime before it tells a caller that it is
/// ready, and then serves until the future completes. Without it SIGTERM,
/// which service managers send, ends the process at once and leaves the
/// discovery socket behind. A command that waits uses `run_async` instead.
///
/// # Errors
///
/// [`CliError::Runtime`] when the signal handling cannot be set up.
///
/// # Panics
///
/// When called outside a tokio runtime.
pub fn shutdown_signal() -> Result<impl Future<Output = ()> + Send + 'static, CliError> {
    let hold = Hold::server().map_err(CliError::Runtime)?;
    let mut interrupt = signal(SignalKind::interrupt()).map_err(CliError::Runtime)?;
    let mut terminate = signal(SignalKind::terminate()).map_err(CliError::Runtime)?;
    // One that arrived between the two steps above has not reached tokio.
    let arrived = hold.stopping();
    Ok(async move {
        if !arrived {
            tokio::select! {
                _ = interrupt.recv() => {}
                _ = terminate.recv() => {}
            }
        }
        hold.stopped();
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use signal_hook::consts::{SIGINT, SIGTERM};

    #[tokio::test]
    async fn sigterm_and_sigint_each_complete_it() {
        for sig in [SIGTERM, SIGINT] {
            let stop = shutdown_signal().unwrap();
            // Raised before the first poll: it must not be lost.
            signal_hook::low_level::raise(sig).unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(5), stop)
                .await
                .expect("the signal completes the future");
        }
    }
}
