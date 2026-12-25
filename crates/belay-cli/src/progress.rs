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
//! * indicatif draws through [`Screen`], not on the terminal itself, so that a
//!   terminal that has gone away cannot make it panic.
//! * The bar is never coloured, so `NO_COLOR` needs no special case.
//! * The JSON format gets nothing. Progress is shown only when standard error
//!   would carry text, so the lines of standard error stay warnings and then
//!   the error, as the contract says.
//! * Whatever else the process writes while a bar is live goes through
//!   `suspend`, and [`Cli::finish`] clears the bar before it writes the result.
//! * SIGINT ends the process before the drop of the [`Progress`] runs, so the
//!   `signals` module removes the display with [`clear_live_then`].

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once, PoisonError};
use std::time::Duration;

use belay_core::{Env, Format, Progress};
use console::Term;
use indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle, TermLike};

use crate::Cli;

/// How often a bar is drawn again with no new report, which moves the spinner
/// and shows the last report when its draw was rate limited.
const TICK: Duration = Duration::from_millis(100);

/// The displays of this process that are on a terminal, for [`clear_live_then`].
static LIVE: Mutex<Vec<Display>> = Mutex::new(Vec::new());

/// Whether standard error should show progress: it is a terminal, it carries
/// text, and no agent is reading the captured output.
pub(crate) fn visible(env: &Env, error_format: Format) -> bool {
    env.stderr_tty && error_format == Format::Text && env.marker().is_none()
}

/// The progress bars of a [`Cli`], which share standard error.
#[derive(Clone)]
pub(crate) struct Display {
    pub(crate) bars: MultiProgress,
    /// Set once nothing more may be drawn.
    shut: Arc<AtomicBool>,
}

impl Display {
    /// Removes the bars from the terminal and draws them no more.
    pub(crate) fn close(&self) {
        // Set while the lines are lifted and the display is locked, so no tick
        // of another thread draws them again.
        self.bars
            .suspend(|| self.shut.store(true, Ordering::Relaxed));
    }
}

/// The display for a [`Cli`]: drawn on standard error when `visible`, else
/// hidden. A visible display is registered in [`LIVE`] here, once, because every
/// bar of the `Cli` shares it.
pub(crate) fn display(visible: bool) -> Display {
    display_in(&LIVE, visible)
}

/// [`display`] with the registry named, so a test can own it.
fn display_in(live: &Mutex<Vec<Display>>, visible: bool) -> Display {
    let shut = Arc::new(AtomicBool::new(false));
    let target = if visible {
        screen(Arc::clone(&shut))
    } else {
        ProgressDrawTarget::hidden()
    };
    let display = Display {
        bars: MultiProgress::with_draw_target(target),
        shut,
    };
    if visible {
        live.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(display.clone());
    }
    display
}

/// Draws on standard error, when that is a terminal that can show a bar, until
/// `shut` is set.
fn screen(shut: Arc<AtomicBool>) -> ProgressDrawTarget {
    let term = Term::buffered_stderr();
    // What `ProgressDrawTarget::stderr` checks before it draws.
    if !term.is_term() || console::is_dumb() {
        return ProgressDrawTarget::hidden();
    }
    ProgressDrawTarget::term_like_with_hz(Box::new(Screen { term, shut }), 20)
}

/// The terminal on standard error, as indicatif draws on it.
///
/// indicatif unwraps the writes that lift the bars off the screen for a line
/// and put them back, so a terminal that is gone would make it panic, and panic
/// again when the bar is dropped, which aborts the process. No failure is
/// therefore passed on to it: a terminal that fails once is written no more.
#[derive(Debug)]
struct Screen {
    term: Term,
    shut: Arc<AtomicBool>,
}

impl Screen {
    fn write(&self, op: impl FnOnce(&Term) -> io::Result<()>) -> io::Result<()> {
        if !self.shut.load(Ordering::Relaxed) && op(&self.term).is_err() {
            self.shut.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
}

impl TermLike for Screen {
    fn width(&self) -> u16 {
        self.term.size().1
    }

    fn height(&self) -> u16 {
        self.term.size().0
    }

    fn move_cursor_up(&self, n: usize) -> io::Result<()> {
        self.write(|term| term.move_cursor_up(n))
    }

    fn move_cursor_down(&self, n: usize) -> io::Result<()> {
        self.write(|term| term.move_cursor_down(n))
    }

    fn move_cursor_right(&self, n: usize) -> io::Result<()> {
        self.write(|term| term.move_cursor_right(n))
    }

    fn move_cursor_left(&self, n: usize) -> io::Result<()> {
        self.write(|term| term.move_cursor_left(n))
    }

    fn write_line(&self, s: &str) -> io::Result<()> {
        self.write(|term| term.write_line(s))
    }

    fn write_str(&self, s: &str) -> io::Result<()> {
        self.write(|term| term.write_str(s))
    }

    fn clear_line(&self) -> io::Result<()> {
        self.write(|term| term.clear_line())
    }

    fn flush(&self) -> io::Result<()> {
        self.write(Term::flush)
    }
}

/// Whether this process has a display on a terminal.
pub(crate) fn shown() -> bool {
    !LIVE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty()
}

/// Removes every bar of this process from the terminal and calls `then` while no
/// other thread can draw one. For the end of an interrupted process, where the
/// bars are not dropped.
pub(crate) fn clear_live_then(then: impl FnOnce()) {
    let live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
    suspend_all(&live, then);
}

fn suspend_all(displays: &[Display], then: impl FnOnce()) {
    match displays {
        [] => then(),
        [first, rest @ ..] => first.bars.suspend(|| suspend_all(rest, then)),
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
    ///
    /// Do not hold `std::io::stderr().lock()` across a report or a log line
    /// while the value is alive: the thread that redraws the bar holds the
    /// display and waits for standard error, so the two wait for each other.
    pub fn progress(&self) -> CliProgress {
        let bar = self.display.bars.add(ProgressBar::new_spinner());
        bar.set_style(spinner());
        CliProgress {
            bar,
            ticking: Once::new(),
        }
    }
}

/// The [`Progress`] of [`Cli::progress`].
pub struct CliProgress {
    bar: ProgressBar,
    /// Done once the first report has started the steady tick, so that nothing
    /// is drawn before there is something to show.
    ticking: Once,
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
        // The message last: with a steady tick, a new position alone is not
        // drawn until the next tick.
        self.bar.set_position(done);
        self.bar.set_message(message.to_owned());
        if !self.bar.is_hidden() {
            // Dropping the bar stops the tick.
            self.ticking.call_once(|| self.bar.enable_steady_tick(TICK));
        }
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

    use super::*;

    #[test]
    fn many_bars_on_one_display_register_one_display() {
        let live = Mutex::new(Vec::new());
        let display = display_in(&live, true);
        for _ in 0..100 {
            drop(display.bars.add(ProgressBar::new_spinner()));
        }
        assert_eq!(live.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_hidden_display_registers_nothing() {
        let live = Mutex::new(Vec::new());
        let display = display_in(&live, false);
        drop(display.bars.add(ProgressBar::new_spinner()));
        assert!(live.lock().unwrap().is_empty());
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
