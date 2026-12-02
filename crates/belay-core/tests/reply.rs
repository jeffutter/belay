//! `Reply` and `RawText`: one result type for a command with several, and text
//! written as it is.

use belay_core::{RawText, Render, Reply, Report, Status, Style, Warning};
use serde::Serialize;

const PLAIN: Style = Style { color: false };

#[derive(Serialize, belay_core::Report)]
#[report(done)]
struct Saved {
    id: u32,
}

impl Render for Saved {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string(self)
    }

    fn text(&self, _: &Style) -> String {
        format!("saved {}", self.id)
    }
}

/// A result with a warning and a status that is not done.
struct Late;

impl Report for Late {
    fn status(&self) -> Status {
        Status::TimedOut
    }

    fn warnings(&self) -> &[Warning] {
        static WARNINGS: [Warning; 1] = [Warning(String::new())];
        &WARNINGS
    }
}

impl Render for Late {
    fn json(&self) -> serde_json::Result<String> {
        Ok("{}".into())
    }

    fn text(&self, _: &Style) -> String {
        "late".into()
    }
}

#[test]
fn a_reply_delegates_to_the_result_it_holds() {
    let reply = Reply::new(Saved { id: 3 });
    assert_eq!(reply.json().unwrap(), r#"{"id":3}"#);
    assert_eq!(reply.text(&PLAIN), "saved 3");
    assert_eq!(reply.raw(), None);
    assert_eq!(reply.status(), Status::Done);
    assert!(reply.warnings().is_empty());

    let reply = Reply::new(Late);
    assert_eq!(reply.json().unwrap(), "{}");
    assert_eq!(reply.status(), Status::TimedOut);
    assert_eq!(reply.warnings().len(), 1);
}

#[test]
fn replies_of_different_results_have_one_type() {
    let replies: Vec<Reply> = vec![
        Reply::new(Saved { id: 1 }),
        Reply::new(RawText::line("x")),
        Reply::new(RawText::empty()),
    ];
    assert_eq!(replies.len(), 3);
}

#[test]
fn raw_text_replaces_both_formats() {
    let raw = RawText::line("hello");
    assert_eq!(raw.raw(), Some(&b"hello\n"[..]));
    assert_eq!(raw.json().unwrap(), "");
    assert_eq!(raw.text(&PLAIN), "");
    assert_eq!(raw.status(), Status::Done);
    assert_eq!(raw.status().exit(), 0);
    assert!(raw.warnings().is_empty());
}

#[test]
fn raw_text_with_findings_exits_with_one() {
    for raw in [RawText::line_findings("bad"), RawText::findings("bad\n")] {
        assert_eq!(raw.raw(), Some(&b"bad\n"[..]));
        assert_eq!(raw.status(), Status::Findings);
        assert_eq!(raw.status().exit(), 1);
    }
    let reply = Reply::new(RawText::with_status("t", Status::TimedOut));
    assert_eq!(reply.status().exit(), 7);
    assert_eq!(reply.raw(), Some(&b"t"[..]));
}

#[test]
fn empty_raw_text_writes_nothing_and_is_done() {
    let raw = RawText::empty();
    assert_eq!(raw.raw(), Some(&b""[..]));
    assert_eq!(raw.status(), Status::Done);
}

#[test]
fn raw_defaults_to_none() {
    assert_eq!(Saved { id: 1 }.raw(), None);
    assert_eq!(Late.raw(), None);
    assert_eq!(Reply::new(Late).raw(), None);
}
