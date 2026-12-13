use serde::Serialize;

/// How a command that produced a result ended. A failure is an error instead.
///
/// Matching on one needs a wildcard arm, because statuses may be added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Status {
    Done,
    /// The wait ran out of time.
    TimedOut,
    /// A check ran and found problems.
    Findings,
}

impl Status {
    /// The process exit status.
    pub fn exit(self) -> u8 {
        match self {
            Self::Done => 0,
            Self::TimedOut => 7,
            Self::Findings => 1,
        }
    }
}

/// Something the caller should know that did not stop the command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Warning(pub String);

/// The outcome of a command that produced a result.
pub trait Report {
    fn status(&self) -> Status;
    fn warnings(&self) -> &[Warning];
}
