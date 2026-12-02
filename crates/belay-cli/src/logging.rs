//! Logging for a tool, through `tracing`.
//!
//! A tool and the libraries it uses write log lines with the `tracing` macros
//! (`tracing::info!` and the others). [`Cli::init_logging`] decides where they
//! go: standard error, so that standard output keeps only results.

use std::io;

use tracing_subscriber::EnvFilter;

use crate::Cli;

impl Cli {
    /// Sends `tracing` events to standard error, as one line each.
    ///
    /// The level comes from the tool's `<PREFIX>_LOG` variable, which takes
    /// the `RUST_LOG` syntax (`debug`, or `info,hyper=warn`). Without it, or
    /// with a value that does not parse, the level is `info`. Colour follows
    /// [`Cli::style`], but for standard error.
    ///
    /// Call it once, in a command that logs, such as a server. When the process
    /// already has a `tracing` subscriber, this does nothing.
    pub fn init_logging(&self) {
        let variable = format!("{}_LOG", self.tool().env_prefix);
        let filter = self
            .env()
            .get(&variable)
            .and_then(|spec| EnvFilter::try_new(spec).ok())
            .unwrap_or_else(|| EnvFilter::new("info"));
        let color = self.env().stderr_tty && self.env().get_os("NO_COLOR").is_none();
        // A subscriber that is already set is the tool's choice; keep it.
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(color)
            .with_writer(io::stderr)
            .try_init();
    }
}
