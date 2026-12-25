//! Logging for a tool, through `tracing`.
//!
//! A tool and the libraries it uses write log lines with the `tracing` macros
//! (`tracing::info!` and the others). [`Cli::init_logging`] decides where they
//! go: standard error, so that standard output keeps only results.

use std::io::{self, Write};

use indicatif::MultiProgress;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::MakeWriter;

use crate::Cli;

impl Cli {
    /// Sends `tracing` events to standard error, as one line each.
    ///
    /// The level comes from the tool's `<PREFIX>_LOG` variable, which takes
    /// the `RUST_LOG` syntax (`debug`, or `info,hyper=warn`). Without it, or
    /// with a value that does not parse, the level is `info`. A word without
    /// `=` must be a level: a target on its own, which `RUST_LOG` allows, is
    /// written `hyper=trace`. Colour follows
    /// [`Cli::style`], but for standard error.
    ///
    /// Call it once, in a command that logs, such as a server. When the process
    /// already has a `tracing` subscriber, this does nothing.
    pub fn init_logging(&self) {
        let variable = format!("{}_LOG", self.tool().env_prefix);
        let filter = filter(self.env().get(&variable));
        let color = self.env().stderr_tty && !self.env().no_color();
        // A subscriber that is already set is the tool's choice; keep it.
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(color)
            .with_writer(SuspendedStderr(self.display.bars.clone()))
            // A line that cannot be written, as when the reader is gone, is
            // dropped. Reporting it would mean `eprintln!`, which panics.
            .log_internal_errors(false)
            .try_init();
    }
}

/// The filter for the value of `<PREFIX>_LOG`.
fn filter(spec: Option<&str>) -> EnvFilter {
    spec.filter(|spec| !has_unknown_level(spec))
        .and_then(|spec| EnvFilter::try_new(spec).ok())
        .unwrap_or_else(|| EnvFilter::new("info"))
}

/// Whether a part of `spec` is a single word that is not a level. `EnvFilter`
/// reads such a word as the name of a target and turns everything else off, so
/// a mistyped level would silence the tool.
fn has_unknown_level(spec: &str) -> bool {
    // The fields of a span directive hold commas and need no level.
    !spec.contains('[')
        && spec
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty() && !part.contains('='))
            .any(|word| word.parse::<LevelFilter>().is_err())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistyped_level_is_info() {
        for spec in ["debgu", "verbose", "warn,debgu", "hyper=verbose"] {
            assert_eq!(filter(Some(spec)).to_string(), "info", "{spec}");
        }
    }

    #[test]
    fn a_spec_of_levels_and_targets_is_used_as_written() {
        for spec in ["debug", "OFF", "hyper=debug", "info,hyper=warn"] {
            let expected = EnvFilter::new(spec).to_string();
            assert_eq!(filter(Some(spec)).to_string(), expected, "{spec}");
        }
        assert_eq!(filter(None).to_string(), "info");
    }
}
