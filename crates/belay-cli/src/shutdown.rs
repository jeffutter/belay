//! The stop signals of a server.

use std::future::Future;

use tokio::signal::unix::{SignalKind, signal};

use crate::CliError;

/// Starts catching SIGINT and SIGTERM, and returns a future that completes when
/// either arrives. A signal that arrives before the future is first polled is
/// not lost.
///
/// A server calls this in its own runtime before it tells a caller that it is
/// ready, and then serves until the future completes. Without it SIGTERM,
/// which service managers send, ends the process at once and leaves the
/// discovery socket behind. A command that waits uses
/// [`run_async`](crate::run_async) instead.
///
/// # Errors
///
/// [`CliError::Runtime`] when the signal handling cannot be set up.
///
/// # Panics
///
/// When called outside a tokio runtime.
pub fn shutdown_signal() -> Result<impl Future<Output = ()> + Send + 'static, CliError> {
    let mut interrupt = signal(SignalKind::interrupt()).map_err(CliError::Runtime)?;
    let mut terminate = signal(SignalKind::terminate()).map_err(CliError::Runtime)?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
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
