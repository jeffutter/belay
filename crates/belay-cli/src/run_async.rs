//! The runner for a command that waits, and the errors of the process adapter.

use std::future::Future;
use std::io;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use belay_core::{Categorize, Category};
use signal_hook::consts::SIGINT;
use thiserror::Error;
use tokio::runtime::Builder;
use tokio::signal::unix::{SignalKind, signal};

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
/// own runtime and handles its own signals.
///
/// On SIGINT while `f` runs, `f` is dropped, then the runtime, and then the
/// process ends by the signal, so this does not return. Dropping the runtime
/// waits for its blocking threads. A second SIGINT during that wait does
/// nothing.
///
/// Once `f` has finished, and after this returns, SIGINT ends the process by
/// the signal at once. This holds until the next call, also in a process that
/// started with SIGINT ignored, and also when the caller later adds its own
/// handler through tokio or `signal-hook`. With calls on several threads, it
/// holds while the work of none of them is running. SIGTERM keeps its default
/// action.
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
        // Registered before `f` first runs, so no signal `f` provokes is lost.
        let mut interrupt = signal(SignalKind::interrupt()).map_err(CliError::Runtime)?;
        // After the line above, so SIGINT always has an effect. Before `f`, so
        // that `f` is dropped first, also in a panic.
        let running = Running::enter().map_err(CliError::Runtime)?;
        let f = pin!(f);
        let output = tokio::select! {
            biased;
            Some(()) = interrupt.recv() => None,
            output = f => Some(output),
        };
        Ok((output, running))
    });
    // `running` outlives this match arm only when interrupted, so a second
    // SIGINT does nothing while the runtime is dropped.
    let (output, running) = ended?;
    match output {
        Some(output) => {
            // Before the runtime, whose drop may wait for a long time.
            drop(running);
            drop(runtime);
            Ok(output)
        }
        None => {
            drop(runtime);
            // The caller's progress display is not dropped on this path.
            crate::progress::clear_live();
            signal_hook::low_level::emulate_default_handler(SIGINT).map_err(CliError::Runtime)?;
            // The default action of SIGINT ends the process before this.
            std::process::abort()
        }
    }
}

/// tokio never removes its SIGINT handler, so without a second action SIGINT
/// would do nothing once no run is left to receive it. That action is the
/// default one, switched on by a flag.
struct DefaultAction {
    /// The calls of [`run_async`] whose work has not finished.
    running: usize,
    /// True while `running` is zero. Registered by the first call, and only
    /// once, because a registration is never removed.
    enabled: Option<Arc<AtomicBool>>,
}

static DEFAULT_ACTION: Mutex<DefaultAction> = Mutex::new(DefaultAction {
    running: 0,
    enabled: None,
});

fn default_action() -> MutexGuard<'static, DefaultAction> {
    // Nothing panics while the lock is held.
    DEFAULT_ACTION
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// While one of these exists, SIGINT does not take its default action.
struct Running;

impl Running {
    fn enter() -> io::Result<Self> {
        let mut action = default_action();
        if let Some(enabled) = &action.enabled {
            enabled.store(false, Ordering::SeqCst);
        } else {
            let enabled = Arc::new(AtomicBool::new(false));
            signal_hook::flag::register_conditional_default(SIGINT, Arc::clone(&enabled))?;
            action.enabled = Some(enabled);
        }
        action.running += 1;
        Ok(Self)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut action = default_action();
        action.running -= 1;
        if action.running == 0
            && let Some(enabled) = &action.enabled
        {
            enabled.store(true, Ordering::SeqCst);
        }
    }
}
