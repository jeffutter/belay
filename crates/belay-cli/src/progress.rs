//! A progress display for a command that takes a while.
//!
//! [`Cli::progress`] hands a command's logic a [`Progress`]. On a terminal it
//! draws a bar or a spinner on standard error; anywhere else it draws nothing.
//!
//! Decisions, so the next reader does not reopen them:
//!
//! * The drawing is `indicatif`, the standard progress crate. Drawing a bar by
//!   hand (cursor movement, width, redraw rate) was rejected.
//! * `tracing-indicatif` was rejected. It builds a bar for every `tracing`
//!   span, which a tool did not ask for, and it owns a second `MultiProgress`
//!   that [`Cli::progress`] cannot join. The bridge that keeps log lines whole
//!   is small: [`Cli::init_logging`] writes through [`MultiProgress::suspend`].
//! * The bar is never coloured, so `NO_COLOR` needs no special case.
//! * The JSON format gets nothing. Progress is shown only when standard error
//!   would carry text, so the lines of standard error stay warnings and then
//!   the error, as the contract says.
//! * Whatever else the process writes while a bar is live goes through
//!   `suspend`, and [`Cli::finish`] clears the bar before it writes the result.
//! * SIGINT ends the process before the drop of the [`Progress`] runs, so
//!   [`clear_live`] wipes the display from the interrupt path of `run_async`.

use std::sync::{Mutex, PoisonError};

use belay_core::{Env, Format, Progress};
use indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle};

use crate::Cli;

/// The displays of this process that are on a terminal, for [`clear_live`].
static LIVE: Mutex<Vec<MultiProgress>> = Mutex::new(Vec::new());

/// Whether standard error should show progress: it is a terminal, it carries
/// text, and no agent is reading the captured output.
pub(crate) fn visible(env: &Env, error_format: Format) -> bool {
    env.stderr_tty && error_format == Format::Text && env.marker().is_none()
}

/// The display for a [`Cli`]: drawn on standard error when `visible`, else
/// hidden. A visible display is registered in [`LIVE`] here, once, because every
/// bar of the `Cli` shares it.
pub(crate) fn display(visible: bool) -> MultiProgress {
    if visible {
        let bars = MultiProgress::with_draw_target(ProgressDrawTarget::stderr());
        LIVE.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(bars.clone());
        bars
    } else {
        MultiProgress::with_draw_target(ProgressDrawTarget::hidden())
    }
}

/// Removes every bar of this process from the terminal. For the interrupt path,
/// where the process ends without dropping them.
pub(crate) fn clear_live() {
    let live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
    for display in live.iter() {
        // A failure to write to a terminal that is going away is not reported.
        let _ = display.clear();
    }
}

impl Cli {
    /// A [`Progress`] for the command's logic. It draws a bar when the total is
    /// known and a spinner when it is not, on standard error and only when that
    /// is a terminal, the format of errors is text and no agent marker is set.
    /// Otherwise [`Progress::report`] does nothing.
    ///
    /// The bar is removed when the value is dropped, and before [`Cli::finish`]
    /// writes anything, so the result, warnings and errors are written on a
    /// clean line.
    pub fn progress(&self) -> CliProgress {
        let bar = self.bars.add(ProgressBar::new_spinner());
        bar.set_style(spinner());
        CliProgress { bar }
    }
}

/// The [`Progress`] of [`Cli::progress`].
pub struct CliProgress {
    bar: ProgressBar,
}

fn spinner() -> ProgressStyle {
    ProgressStyle::with_template("{spinner} {msg}").expect("the template is valid")
}

fn counted() -> ProgressStyle {
    ProgressStyle::with_template("[{bar:30}] {pos}/{len} {msg}")
        .expect("the template is valid")
        .progress_chars("=> ")
}

impl Progress for CliProgress {
    fn report(&self, done: u64, total: Option<u64>, message: &str) {
        match total {
            Some(total) => {
                if self.bar.length().is_none() {
                    self.bar.set_style(counted());
                }
                self.bar.set_length(total);
            }
            None => {
                if self.bar.length().is_some() {
                    self.bar.unset_length();
                    self.bar.set_style(spinner());
                }
            }
        }
        self.bar.set_message(message.to_owned());
        self.bar.set_position(done);
    }
}

impl Drop for CliProgress {
    fn drop(&mut self) {
        self.bar.finish_and_clear();
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use belay_core::ToolInfo;

    use super::*;
    use crate::{Globals, Parsed};

    const TOOL: ToolInfo = ToolInfo {
        name: "unit",
        env_prefix: "BELAYT_UNIT",
        human_role: None,
        version: "0.0.0",
    };

    #[derive(clap::Parser)]
    struct Root {}

    impl Parsed for Root {
        fn globals(&self) -> Globals {
            Globals::default()
        }
    }

    fn cli(stderr_tty: bool) -> Cli {
        match Cli::parse::<Root>(&TOOL, vec!["unit".into()], env(stderr_tty, &[])) {
            Ok((cli, _)) => cli,
            Err(_) => panic!("the call did not parse"),
        }
    }

    // `LIVE` is process-wide, so these two tests rely on nextest running each
    // test in its own process.
    #[test]
    fn many_bars_on_one_cli_register_one_display() {
        let cli = cli(true);
        for _ in 0..100 {
            drop(cli.progress());
        }
        assert_eq!(LIVE.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_hidden_cli_registers_nothing() {
        let cli = cli(false);
        drop(cli.progress());
        assert!(LIVE.lock().unwrap().is_empty());
    }

    fn env(stderr_tty: bool, vars: &[(&str, &str)]) -> Env {
        Env {
            vars: vars
                .iter()
                .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
                .collect(),
            stdin_tty: false,
            stdout_tty: false,
            stderr_tty,
        }
    }

    #[test]
    fn shown_on_a_terminal_in_text() {
        assert!(visible(&env(true, &[]), Format::Text));
    }

    #[test]
    fn not_shown_without_a_terminal() {
        assert!(!visible(&env(false, &[]), Format::Text));
    }

    #[test]
    fn not_shown_in_json() {
        assert!(!visible(&env(true, &[]), Format::Json));
    }

    #[test]
    fn not_shown_for_an_agent() {
        assert!(!visible(&env(true, &[("CLAUDECODE", "1")]), Format::Text));
    }
}
