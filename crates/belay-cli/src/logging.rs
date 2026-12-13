//! Logging for a tool, through `tracing`.
//!
//! A tool and the libraries it uses write log lines with the `tracing` macros
//! (`tracing::info!` and the others). [`Cli::init_logging`] decides where they
//! go: standard error, so that standard output keeps only results.

use std::io::{self, Write};

use indicatif::MultiProgress;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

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
        let color = self.env().stderr_tty && !self.env().no_color();
        // A subscriber that is already set is the tool's choice; keep it.
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(color)
            .with_writer(SuspendedStderr(self.bars.clone()))
            .try_init();
    }
}

/// Standard error, written with the progress bars lifted off the screen, so a
/// log line is not torn by a bar and the bar is drawn again after it.
#[derive(Clone)]
struct SuspendedStderr(MultiProgress);

impl<'a> MakeWriter<'a> for SuspendedStderr {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

impl Write for SuspendedStderr {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.suspend(|| io::stderr().write(buf))
    }

    fn flush(&mut self) -> io::Result<()> {
        io::stderr().flush()
    }
}
