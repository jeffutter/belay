//! What a binary does with its arguments and variables before a command runs.

mod common;

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

use common::{Run, TOOL, command, run};
use serde_json::json;

fn tool(args: &[&str]) -> Run {
    run(TOOL, args, &[])
}

#[test]
fn a_bad_flag_is_a_json_usage_error_on_a_pipe() {
    let message = tool(&["ok", "--bogus"]).json_usage();
    assert!(message.contains("--bogus"), "{message}");
}

#[test]
fn text_reports_a_parse_error_as_text() {
    for args in [["--text", "ok", "--bogus"], ["ok", "--bogus", "--text"]] {
        tool(&args).text_usage();
    }
    run(TOOL, &["ok", "--bogus"], &[("BELAYTT_FORMAT", "text")]).text_usage();
}

#[test]
fn json_outranks_the_format_variable_for_a_parse_error() {
    run(
        TOOL,
        &["ok", "--bogus", "--json"],
        &[("BELAYTT_FORMAT", "text")],
    )
    .json_usage();
}

#[test]
fn both_format_flags_are_a_json_usage_error() {
    tool(&["--json", "--text", "ok"]).json_usage();
    tool(&["ok", "--json", "--text"]).json_usage();
    tool(&["--json", "ok", "--text"]).json_usage();
}

#[test]
fn a_flag_after_two_dashes_does_not_set_the_error_format() {
    tool(&["--", "--text"]).json_usage();
}

#[test]
fn help_and_version_are_results() {
    for args in [&["--help"][..], &["ok", "--help"], &["help"]] {
        let run = tool(args);
        assert_eq!(run.status, Some(0), "{args:?}");
        assert!(run.out().contains("Usage:"), "{}", run.out());
        assert_eq!(run.stderr, "");
    }
    let version = tool(&["--version"]);
    assert_eq!(version.status, Some(0));
    assert_eq!(
        version.out(),
        format!("belaytt {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(version.stderr, "");
}

#[test]
fn a_bare_call_prints_help_and_fails() {
    let run = tool(&[]);
    assert_eq!(run.status, Some(2));
    assert!(run.out().contains("Usage: belaytt"), "{}", run.out());
    assert_eq!(run.stderr, "");
}

#[test]
fn a_group_without_its_subcommand_gets_its_help_as_the_error() {
    let message = tool(&["group"]).json_usage();
    assert!(message.contains("group [OPTIONS] <COMMAND>"), "{message}");

    let text = tool(&["--text", "group"]);
    assert_eq!(text.status, Some(2));
    assert_eq!(text.out(), "");
    assert!(!text.stderr.starts_with("error: "), "{}", text.stderr);
    assert!(
        text.stderr.contains("group [OPTIONS] <COMMAND>"),
        "{}",
        text.stderr
    );

    let item = tool(&["group", "item"]);
    assert_eq!(item.status, Some(0));
    assert_eq!(item.out_json(), json!({"outcome": "done"}));
}

#[test]
fn a_bad_format_variable_is_a_json_usage_error() {
    let message = run(TOOL, &["ok"], &[("BELAYTT_FORMAT", "yaml")]).json_usage();
    assert_eq!(message, "BELAYTT_FORMAT must be json or text, got \"yaml\"");
}

#[test]
fn an_empty_role_variable_is_ignored() {
    let run = run(TOOL, &["caller"], &[("BELAYTT_ROLE", "")]);
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    let caller = run.out_json();
    assert_eq!(caller["role"], "agent");
    assert_eq!(caller["role_reason"], "default");
}

#[test]
fn a_bad_role_variable_is_a_usage_error() {
    run(TOOL, &["caller"], &[("BELAYTT_ROLE", "bogus")]).json_usage();
}

#[test]
fn a_database_variable_that_is_not_utf8_arrives_unchanged() {
    let value = OsString::from_vec(b"a\xff.db".to_vec());
    let run: Run = command(TOOL)
        .arg("env-db")
        .env("BELAYTT_DB", &value)
        .output()
        .unwrap()
        .into();
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    assert_eq!(run.stdout, value.into_vec());
}

#[test]
fn empty_variables_count_as_unset_for_every_shared_flag() {
    let empty = [
        ("BELAYTT_DB", ""),
        ("BELAYTT_ROLE", ""),
        ("BELAYTT_AUTHOR", ""),
        ("BELAYTT_SESSION", ""),
    ];
    let run = run(TOOL, &["caller"], &empty);
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    assert_eq!(run.out_json()["author"], "agent");
    assert_eq!(run.out_json()["role_reason"], "default");
}

#[test]
fn a_bad_role_variable_is_a_usage_error_even_with_the_flag() {
    run(
        TOOL,
        &["--role", "agent", "caller"],
        &[("BELAYTT_ROLE", "bogus")],
    )
    .json_usage();
}

#[test]
fn an_identity_variable_that_is_not_utf8_is_a_usage_error_even_with_the_flag() {
    for variable in ["BELAYTT_ROLE", "BELAYTT_AUTHOR", "BELAYTT_SESSION"] {
        let value = OsString::from_vec(b"a\xff".to_vec());
        let run: Run = command(TOOL)
            .args([
                "--author",
                "ada",
                "--session",
                "s",
                "--role",
                "agent",
                "caller",
            ])
            .env(variable, &value)
            .output()
            .unwrap()
            .into();
        let message = run.json_usage();
        assert!(message.contains(variable), "{message}");
    }
}

#[test]
fn the_database_flag_holds_only_what_was_typed() {
    let variable = [("BELAYTT_DB", "a.db")];
    let only_variable = run(TOOL, &["global-db"], &variable);
    assert_eq!(only_variable.out_json(), json!({"db": null}));
    for args in [["--db", "b.db", "global-db"], ["global-db", "--db", "b.db"]] {
        let typed = run(TOOL, &args, &variable);
        assert_eq!(typed.out_json(), json!({"db": "b.db"}), "{args:?}");
    }
}

#[test]
fn the_identity_variables_are_reported_as_variables() {
    let variables = [
        ("BELAYTT_ROLE", "agent"),
        ("BELAYTT_AUTHOR", "ada"),
        ("BELAYTT_SESSION", "s1"),
    ];
    let caller = run(TOOL, &["caller"], &variables).out_json();
    assert_eq!(caller["role"], "agent");
    assert_eq!(caller["role_reason"], "variable");
    assert_eq!(caller["author"], "ada");
    assert_eq!(caller["session"], "s1");

    let typed = run(TOOL, &["caller", "--role", "human"], &variables).out_json();
    assert_eq!(typed["role"], "human");
    assert_eq!(typed["role_reason"], "flag");
}

#[test]
fn a_forced_role_beats_the_flag_the_variable_and_a_marker() {
    let env = [("BELAYTT_ROLE", "agent"), ("CLAUDECODE", "1")];
    let caller = run(TOOL, &["caller-as-human", "--role", "agent"], &env).out_json();
    assert_eq!(caller["role"], "human");
    assert_eq!(caller["role_reason"], "forced");
    assert_eq!(caller["author"], "human");

    // Nobody passed a flag.
    let caller = run(TOOL, &["caller-as-human"], &[]).out_json();
    assert_eq!(caller["role_reason"], "forced");
}

#[test]
fn a_forced_role_keeps_the_stated_author_and_session() {
    let env = [("BELAYTT_AUTHOR", "ada"), ("BELAYTT_SESSION", "s1")];
    let caller = run(TOOL, &["caller-as-human"], &env).out_json();
    assert_eq!(caller["role"], "human");
    assert_eq!(caller["author"], "ada");
    assert_eq!(caller["session"], "s1");
}

#[test]
fn usage_lines_list_positionals_in_typed_order() {
    let typed = "note [OPTIONS] <ID> <BODY|--body-file <PATH>>";
    for args in [["note", "--help"], ["help", "note"]] {
        let help = tool(&args);
        assert!(help.out().contains(typed), "{args:?}: {}", help.out());
    }
    let message = tool(&["note", "--bogus"]).json_usage();
    assert!(message.contains(typed), "{message}");
    let note = tool(&["note", "BEL-1", "text"]);
    assert_eq!(note.out_json(), json!(["BEL-1", "text"]));
}

#[test]
fn a_positional_text_that_looks_like_a_flag_is_refused() {
    for args in [
        &["note", "BEL-1", "--jsno"][..],
        &["note", "BEL-1", "--bas=2"],
        &["amend", "BEL-1", "--body-fil=x"],
        &["heading", "--jsno"],
    ] {
        let flag = args.iter().find(|arg| arg.starts_with("--")).unwrap();
        let message = tool(args).json_usage();
        assert!(message.contains(&format!("'{flag}'")), "{message}");
        assert!(message.contains("'--'"), "{message}");
        assert!(!message.contains("\n\n\n"), "{message:?}");
    }
}

#[test]
fn a_positional_of_the_tools_own_is_not_judged_as_a_text() {
    let run = tool(&["own", "a/path", "--not-a-text"]);
    assert_eq!(
        run.out_json(),
        json!(["a/path", "--not-a-text"]),
        "{}",
        run.stderr
    );
}

#[test]
fn a_flag_shaped_text_is_text_after_two_dashes() {
    for (args, expected) in [
        (
            &["note", "BEL-1", "--", "--jsno"][..],
            json!(["BEL-1", "--jsno"]),
        ),
        (
            &["note", "--", "BEL-1", "--a=b c"],
            json!(["BEL-1", "--a=b c"]),
        ),
        (
            &["amend", "BEL-1", "--", "--jsno"],
            json!(["BEL-1", "--jsno"]),
        ),
        (&["heading", "--", "--jsno"], json!("--jsno")),
    ] {
        let run = tool(args);
        assert_eq!(run.out_json(), expected, "{args:?}: {}", run.stderr);
    }
}

#[test]
fn other_hyphen_leading_positional_text_needs_no_escape() {
    for text in [
        "- item",
        "-x",
        "---",
        "--- a rule",
        "-- aside",
        "--force is broken",
    ] {
        let run = tool(&["note", "BEL-1", text]);
        assert_eq!(run.out_json(), json!(["BEL-1", text]), "{}", run.stderr);
    }
}

#[test]
fn the_value_of_an_option_does_not_set_the_error_format() {
    // Each call lacks the identifier.
    for args in [
        &["describe", "--body", "--text"][..],
        &["describe", "--body", "--", "--json", "--bogus"],
    ] {
        tool(args).json_usage();
    }
    for args in [
        &["--text", "describe", "--body", "--json"][..],
        &["describe", "--body", "--", "--text", "--bogus"],
        &["describe", "--body=--json", "--text"],
        &["--db", "d", "describe", "--text", "--body", "x"],
    ] {
        tool(args).text_usage();
    }
}

#[test]
fn a_value_of_two_dashes_does_not_start_the_escaped_arguments() {
    let message = tool(&["amend", "BEL-1", "--tag", "--", "--jsno"]).json_usage();
    assert!(message.contains("--jsno"), "{message}");
}

#[test]
fn help_on_a_pipe_is_plain_when_color_is_forced() {
    for args in [&["--help"][..], &["help", "note"], &["--version"]] {
        let run = run(TOOL, args, &[("CLICOLOR_FORCE", "1")]);
        assert_eq!(run.status, Some(0), "{args:?}: {}", run.stderr);
        assert!(!run.out().contains('\x1b'), "{args:?}: {:?}", run.out());
    }
}
