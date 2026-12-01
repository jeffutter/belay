//! The runner for a command that waits, and the errors of the process adapter.

use std::future::Future;
use std::io;
use std::pin::pin;

use belay_core::{Categorize, Category};
use signal_hook::consts::SIGINT;
use thiserror::Error;
use tokio::runtime::Builder;
use tokio::signal::unix::{SignalKind, signal};

/// A failure of the work every command line tool does around its commands.
#[derive(Debug, Error)]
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
/// own runtime and handles its own signals.
///
/// On SIGINT, `f` is dropped, then the runtime, and then the process ends by
/// the signal, so this does not return. Dropping the runtime waits for its
/// blocking threads. A second SIGINT during that wait does nothing. SIGTERM
/// keeps its default action.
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
    let output = runtime.block_on(async {
        // Registered before `f` first runs, so no signal `f` provokes is lost.
        let mut interrupt = signal(SignalKind::interrupt()).map_err(CliError::Runtime)?;
        let f = pin!(f);
        Ok(tokio::select! {
            biased;
            Some(()) = interrupt.recv() => None,
            output = f => Some(output),
        })
    });
    drop(runtime);
    match output? {
        Some(output) => Ok(output),
        None => {
            signal_hook::low_level::emulate_default_handler(SIGINT).map_err(CliError::Runtime)?;
            // The default action of SIGINT ends the process before this.
            std::process::abort()
        }
    }
}
