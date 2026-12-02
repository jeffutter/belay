//! Writing results, warnings and errors.
//!
//! Results go to standard output; warnings and errors go to standard error. A
//! pipe the reader has closed ends the writing to that stream and changes
//! nothing else. Any other failure to write is [`CliError::Output`].

use std::io::{self, Write};
use std::process::ExitCode;

use belay_core::{Categorize, Category, ErrorBody, Format, Render, Warning};

use crate::{Cli, CliError};

impl Cli {
    /// Writes `value` and then its warnings now, and flushes, for a command
    /// that prints before it ends.
    ///
    /// # Errors
    ///
    /// [`CliError::Serialize`] or [`CliError::Output`]. A closed pipe is not an
    /// error.
    pub fn emit<T: Render>(&self, value: &T) -> Result<(), CliError> {
        let result = match self.payload(value) {
            Ok(payload) => write(&mut **self.out.borrow_mut(), &payload),
            Err(error) => Err(error),
        };
        // Every warning is tried, whatever became of the writes before it.
        let mut written = result;
        for warning in value.warnings() {
            written = written.and(self.write_warning(warning));
        }
        written
    }

    /// Writes `warning` to standard error now, for a call that is about to
    /// fail. The warnings of a result are written with it.
    pub fn warn(&self, warning: &Warning) {
        // A command about to fail reports that failure, not this one.
        let _ = self.write_warning(warning);
    }

    /// Writes the outcome of the command and returns the status to end the
    /// process with.
    pub fn finish<T: Render, E: Categorize>(self, r: Result<T, E>) -> ExitCode {
        ExitCode::from(self.conclude(r))
    }

    /// Writes the help of `cmd` for a call that named nothing to do, and
    /// returns the usage status.
    pub fn help_as_usage(self, mut cmd: clap::Command) -> ExitCode {
        let help = cmd.render_help().to_string();
        let written = write(&mut **self.out.borrow_mut(), help.as_bytes());
        ExitCode::from(match written {
            Ok(()) => Category::Usage.exit(),
            Err(error) => self.fail(&error),
        })
    }

    /// [`Cli::finish`], with the status as a number.
    fn conclude<T: Render, E: Categorize>(self, r: Result<T, E>) -> u8 {
        match r {
            Ok(value) => match self.emit(&value) {
                Ok(()) => value.status().exit(),
                Err(error) => self.fail(&error),
            },
            Err(error) => self.fail(&error),
        }
    }

    /// Writes `error` and returns its status.
    fn fail<E: Categorize>(&self, error: &E) -> u8 {
        print_error(
            &mut **self.err.borrow_mut(),
            self.error_format,
            &ErrorBody::new(error),
        );
        error.category().exit()
    }

    /// The bytes that stand for `value` on standard output.
    fn payload<T: Render>(&self, value: &T) -> Result<Vec<u8>, CliError> {
        if let Some(raw) = value.raw() {
            return Ok(raw.to_vec());
        }
        let text = match self.format().0 {
            Format::Json => {
                let mut json = value.json().map_err(CliError::Serialize)?;
                json.push('\n');
                json
            }
            Format::Text => {
                let mut text = value.text(&self.style());
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text
            }
        };
        Ok(text.into_bytes())
    }

    fn write_warning(&self, warning: &Warning) -> Result<(), CliError> {
        let line = format!("warning: {}\n", warning.0);
        write(&mut **self.err.borrow_mut(), line.as_bytes())
    }

    #[cfg(test)]
    fn with_writers(mut self, out: impl Write + 'static, err: impl Write + 'static) -> Cli {
        self.out = std::cell::RefCell::new(Box::new(out));
        self.err = std::cell::RefCell::new(Box::new(err));
        self
    }
}

/// Writes one line of a log to standard error, for output that is neither a
/// command's result nor a warning of it, such as a server's per-request line.
/// A failed write is ignored: a log line must never fail the work it describes.
pub fn log_line(text: &str) {
    write_log_line(&mut io::stderr().lock(), text);
}

fn write_log_line(stream: &mut dyn Write, text: &str) {
    let _ = write(stream, format!("{text}\n").as_bytes());
}

/// Writes all of `bytes` to a standard stream and flushes it.
fn write(stream: &mut dyn Write, bytes: &[u8]) -> Result<(), CliError> {
    deliver(stream.write_all(bytes).and_then(|()| stream.flush()))
}

/// Judges the result of writing to a standard stream. A reader that closed the
/// pipe has all it wants, so that is no failure.
pub(crate) fn deliver(written: io::Result<()>) -> Result<(), CliError> {
    match written {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(CliError::Output(error)),
        _ => Ok(()),
    }
}

/// Writes an error to standard error in `format`.
pub(crate) fn print_error(stream: &mut dyn Write, format: Format, body: &ErrorBody) {
    let line = match format {
        Format::Json => {
            let json = serde_json::to_string(body).expect("an error body is two strings");
            format!("{json}\n")
        }
        Format::Text => format!("error: {}\n", body.message),
    };
    // There is nowhere to report a failure to write to standard error.
    let _ = write(stream, line.as_bytes());
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use belay_core::{Env, Report, Status, Style, ToolInfo};
    use thiserror::Error;

    use super::*;
    use crate::{Globals, Parsed};

    #[test]
    fn a_log_line_ends_with_a_newline_and_a_failed_write_is_ignored() {
        let mut bytes = Vec::new();
        write_log_line(&mut bytes, "serving");
        assert_eq!(bytes, b"serving\n");

        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        write_log_line(&mut Broken, "lost");
    }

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

    /// A result with a given text form, JSON form and raw bytes.
    #[derive(Default)]
    struct Fixed {
        text: &'static str,
        raw: Option<&'static [u8]>,
        unserializable: bool,
        warnings: Vec<Warning>,
    }

    impl Report for Fixed {
        fn status(&self) -> Status {
            Status::TimedOut
        }

        fn warnings(&self) -> &[Warning] {
            &self.warnings
        }
    }

    impl Render for Fixed {
        fn json(&self) -> serde_json::Result<String> {
            if self.unserializable {
                // A map key that is not a string.
                let map = std::collections::HashMap::from([((1, 2), 3)]);
                return serde_json::to_string(&map);
            }
            serde_json::to_string(self.text)
        }

        fn text(&self, _: &Style) -> String {
            self.text.to_owned()
        }

        fn raw(&self) -> Option<&[u8]> {
            self.raw
        }
    }

    #[derive(Debug, Error)]
    #[error("no such thing")]
    struct Missing;

    impl Categorize for Missing {
        fn category(&self) -> Category {
            Category::NotFound
        }
    }

    /// A stream whose content the test can read after the `Cli` is gone.
    #[derive(Clone, Default)]
    struct Buffer(Rc<RefCell<Vec<u8>>>);

    impl Buffer {
        fn text(&self) -> String {
            String::from_utf8(self.0.borrow().clone()).unwrap()
        }
    }

    impl Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A stream that fails, on the write or only on the flush.
    struct Failing {
        kind: io::ErrorKind,
        on_flush: bool,
    }

    impl Write for Failing {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.on_flush {
                Ok(bytes.len())
            } else {
                Err(self.kind.into())
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(self.kind.into())
        }
    }

    fn cli(format: &str) -> Cli {
        let mut env = Env::default();
        env.vars
            .insert("BELAYT_UNIT_FORMAT".to_owned(), format.into());
        match Cli::parse::<Root>(&TOOL, vec!["unit".into()], env) {
            Ok((cli, _)) => cli,
            Err(_) => panic!("the call did not parse"),
        }
    }

    /// The status and both streams of finishing `result`.
    fn finished(format: &str, result: Result<Fixed, Missing>) -> (u8, String, String) {
        let (out, err) = (Buffer::default(), Buffer::default());
        let status = cli(format)
            .with_writers(out.clone(), err.clone())
            .conclude(result);
        (status, out.text(), err.text())
    }

    fn text(text: &'static str) -> Result<Fixed, Missing> {
        Ok(Fixed {
            text,
            ..Fixed::default()
        })
    }

    #[test]
    fn text_gets_one_newline_when_it_has_none() {
        for (given, written) in [("a", "a\n"), ("a\n", "a\n"), ("a\n\n", "a\n\n")] {
            assert_eq!(
                finished("text", text(given)),
                (7, written.to_owned(), String::new())
            );
        }
    }

    #[test]
    fn empty_text_writes_nothing() {
        assert_eq!(
            finished("text", text("")),
            (7, String::new(), String::new())
        );
    }

    #[test]
    fn json_always_gets_a_newline() {
        assert_eq!(finished("json", text("a")).1, "\"a\"\n");
    }

    #[test]
    fn raw_bytes_are_unchanged_in_both_formats() {
        for format in ["json", "text"] {
            let raw = Fixed {
                raw: Some(b"raw"),
                ..Fixed::default()
            };
            assert_eq!(finished(format, Ok(raw)).1, "raw", "{format}");
        }
    }

    #[test]
    fn an_error_is_written_in_the_error_format() {
        assert_eq!(
            finished("text", Err(Missing)),
            (3, String::new(), "error: no such thing\n".to_owned())
        );
        assert_eq!(
            finished("json", Err(Missing)).2,
            "{\"error\":{\"code\":\"not_found\",\"message\":\"no such thing\"}}\n"
        );
    }

    #[test]
    fn a_result_that_cannot_serialize_fails() {
        let value = Fixed {
            unserializable: true,
            ..Fixed::default()
        };
        let (status, out, err) = finished("json", Ok(value));
        assert_eq!((status, &*out), (1, ""));
        assert!(err.contains("cannot serialize the result: "), "{err}");
    }

    fn warned() -> Result<Fixed, Missing> {
        Ok(Fixed {
            text: "a",
            warnings: vec![Warning("careful".to_owned())],
            ..Fixed::default()
        })
    }

    #[test]
    fn another_write_error_is_the_last_line_and_exits_8() {
        for on_flush in [false, true] {
            let failing = Failing {
                kind: io::ErrorKind::StorageFull,
                on_flush,
            };
            let err = Buffer::default();
            let status = cli("text")
                .with_writers(failing, err.clone())
                .conclude(warned());
            assert_eq!(status, 8);
            let err = err.text();
            assert!(
                err.starts_with("warning: careful\nerror: cannot write the output: "),
                "{err}"
            );
        }
    }

    #[test]
    fn a_broken_pipe_keeps_the_status_and_the_warnings() {
        for on_flush in [false, true] {
            let failing = Failing {
                kind: io::ErrorKind::BrokenPipe,
                on_flush,
            };
            let err = Buffer::default();
            let status = cli("text")
                .with_writers(failing, err.clone())
                .conclude(warned());
            assert_eq!(status, 7);
            assert_eq!(err.text(), "warning: careful\n");
        }
    }

    #[test]
    fn a_warning_that_cannot_be_written_exits_8_unless_the_pipe_broke() {
        for (kind, status) in [
            (io::ErrorKind::StorageFull, 8),
            (io::ErrorKind::BrokenPipe, 7),
        ] {
            let failing = Failing {
                kind,
                on_flush: false,
            };
            let out = Buffer::default();
            let cli = cli("text").with_writers(out.clone(), failing);
            assert_eq!(cli.conclude(warned()), status, "{kind:?}");
            assert_eq!(out.text(), "a\n");
        }
    }

    #[test]
    fn emit_writes_the_value_then_its_warnings() {
        let both = Buffer::default();
        let cli = cli("text").with_writers(both.clone(), both.clone());
        cli.warn(&Warning("first".to_owned()));
        cli.emit(&warned().unwrap()).unwrap();
        assert_eq!(both.text(), "warning: first\na\nwarning: careful\n");
    }
}
