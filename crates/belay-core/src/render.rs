use crate::{Env, Report, Status, Warning};

/// How text output may be decorated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub color: bool,
}

impl Style {
    /// How to decorate text written to standard output: in colour when it is a
    /// terminal and `NO_COLOR` is unset or empty, as the contract states. A
    /// surface that has no `Cli`, such as a server's terminal interface, builds
    /// its style here rather than repeating the rule.
    pub fn from_env(env: &Env) -> Self {
        Self {
            color: env.stdout_tty && !env.no_color(),
        }
    }
}

/// A result that can be written out.
pub trait Render: Report {
    /// The result in the JSON format.
    fn json(&self) -> serde_json::Result<String>;

    /// The result in the text format.
    fn text(&self, style: &Style) -> String;

    /// Bytes that, when present, are written unchanged in both formats. Most
    /// results have none, which is the default.
    fn raw(&self) -> Option<&[u8]> {
        None
    }
}

/// A result of any type that can be written out, so a command with several
/// result types returns one type and needs no wrapper of its own.
pub struct Reply(Box<dyn Render>);

// There is no `impl<T: Render> From<T> for Reply`: `Reply` is itself `Render`,
// so it overlaps the standard `From<T> for T` (E0119). Use `Reply::new`.
impl Reply {
    pub fn new<T: Render + 'static>(result: T) -> Self {
        Self(Box::new(result))
    }
}

impl Report for Reply {
    fn status(&self) -> Status {
        self.0.status()
    }

    fn warnings(&self) -> &[Warning] {
        self.0.warnings()
    }
}

impl Render for Reply {
    fn json(&self) -> serde_json::Result<String> {
        self.0.json()
    }

    fn text(&self, style: &Style) -> String {
        self.0.text(style)
    }

    fn raw(&self) -> Option<&[u8]> {
        self.0.raw()
    }
}

/// Bytes written unchanged in both formats, with the status the command ends
/// with. [`RawText::empty`] is for a command that prints nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawText {
    bytes: Vec<u8>,
    status: Status,
}

impl RawText {
    /// `bytes`, and the command is [`Status::Done`].
    pub fn done(bytes: impl Into<Vec<u8>>) -> Self {
        Self::with_status(bytes, Status::Done)
    }

    /// `bytes`, and the command is [`Status::Findings`]: it exits with 1.
    pub fn findings(bytes: impl Into<Vec<u8>>) -> Self {
        Self::with_status(bytes, Status::Findings)
    }

    pub fn with_status(bytes: impl Into<Vec<u8>>, status: Status) -> Self {
        Self {
            bytes: bytes.into(),
            status,
        }
    }

    /// Nothing is written and the command is done.
    pub fn empty() -> Self {
        Self::done(Vec::new())
    }

    /// `text` and a newline, as [`Status::Done`].
    pub fn line(text: &str) -> Self {
        Self::done(format!("{text}\n"))
    }

    /// `text` and a newline, as [`Status::Findings`].
    pub fn line_findings(text: &str) -> Self {
        Self::findings(format!("{text}\n"))
    }
}

impl Report for RawText {
    fn status(&self) -> Status {
        self.status
    }

    fn warnings(&self) -> &[Warning] {
        &[]
    }
}

impl Render for RawText {
    fn json(&self) -> serde_json::Result<String> {
        Ok(String::new())
    }

    fn text(&self, _: &Style) -> String {
        String::new()
    }

    fn raw(&self) -> Option<&[u8]> {
        Some(&self.bytes)
    }
}
