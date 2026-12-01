use crate::Report;

/// How text output may be decorated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub color: bool,
}

/// A result that can be written out.
pub trait Render: Report {
    /// The result in the JSON format.
    fn json(&self) -> serde_json::Result<String>;

    /// The result in the text format.
    fn text(&self, style: &Style) -> String;

    /// Bytes that, when present, are written unchanged in both formats.
    fn raw(&self) -> Option<&[u8]>;
}
