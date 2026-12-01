/// Receives news of a long-running command.
pub trait Progress: Send + Sync {
    /// `done` units of work are complete, out of `total` when it is known.
    fn report(&self, done: u64, total: Option<u64>, message: &str);
}

/// Discards every report.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoProgress;

impl Progress for NoProgress {
    fn report(&self, _done: u64, _total: Option<u64>, _message: &str) {}
}
