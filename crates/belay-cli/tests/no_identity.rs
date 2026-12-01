//! A tool without a human role.

mod common;

use common::{Run, run};
use serde_json::{Value, json};

const PLAIN: &str = env!("CARGO_BIN_EXE_belay-testtool-plain");

fn tool(args: &[&str]) -> Run {
    run(PLAIN, args, &[])
}

#[test]
fn there_are_no_identity_flags() {
    for flag in ["--role", "--author", "--session"] {
        let message = tool(&[flag, "agent", "caller"]).json_usage();
        assert!(message.contains(flag), "{message}");
        tool(&["caller", flag, "agent", "--text"]).text_usage();
    }
}

#[test]
fn there_is_no_caller_and_the_identity_variables_are_ignored() {
    for vars in [&[][..], &[("BELAYTP_ROLE", "bogus")]] {
        let run = run(PLAIN, &["caller"], vars);
        assert_eq!(run.status, Some(0), "{}", run.stderr);
        assert_eq!(run.out_json(), Value::Null);
    }
}

#[test]
fn the_format_rules_hold() {
    assert_eq!(tool(&["ok"]).out_json(), json!({"outcome": "done"}));
    assert_eq!(tool(&["ok", "--text"]).out(), "outcome: done\n");
    let text = run(PLAIN, &["ok"], &[("BELAYTP_FORMAT", "text")]);
    assert_eq!(text.out(), "outcome: done\n");
    let marked = run(PLAIN, &["ok"], &[("CLAUDECODE", "1")]);
    assert_eq!(marked.out_json(), json!({"outcome": "done"}));
}

#[test]
fn the_parse_error_rules_hold() {
    tool(&["ok", "--bogus"]).json_usage();
    tool(&["ok", "--bogus", "--text"]).text_usage();
    tool(&["--json", "--text", "ok"]).json_usage();
    tool(&["--", "--text"]).json_usage();
    run(PLAIN, &["ok"], &[("BELAYTP_FORMAT", "yaml")]).json_usage();
    run(PLAIN, &["ok", "--bogus"], &[("BELAYTP_FORMAT", "text")]).text_usage();

    let group = tool(&["group"]).json_usage();
    assert!(group.contains("group [OPTIONS] <COMMAND>"), "{group}");
    let bare = tool(&[]);
    assert_eq!(bare.status, Some(2));
    assert!(bare.out().contains("Usage: belaytp"), "{}", bare.out());
    assert_eq!(bare.stderr, "");
}
