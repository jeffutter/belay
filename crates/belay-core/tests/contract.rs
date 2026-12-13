//! The contract every belay tool relies on: exit statuses, the role rule, the
//! format rule and the diagnostics result.

use std::{ffi::OsString, os::unix::ffi::OsStringExt};

use belay_core::{
    AGENT_MARKERS, Caller, Categorize, Category, DatabaseReport, Diagnostics, EXIT_TABLE, Env,
    Format, FormatReason, FormatReport, IdentityFlags, PathReport, Render, Report, ResolveError,
    Role, RoleReason, RoleReport, ScopeReport, ServerReport, Status, Style, ToolInfo, decide,
    resolve,
};
use serde_json::json;

const TOOL: ToolInfo = ToolInfo {
    name: "t",
    env_prefix: "T",
    human_role: Some("human"),
    version: "1.0.0",
};

const PLAIN: Style = Style { color: false };

/// An environment with these variables and no terminal.
fn env(vars: &[(&str, &str)]) -> Env {
    Env {
        vars: vars
            .iter()
            .map(|&(name, value)| (name.to_owned(), value.into()))
            .collect(),
        ..Env::default()
    }
}

/// The same variables, with all three standard streams on a terminal.
fn terminal(vars: &[(&str, &str)]) -> Env {
    Env {
        stdin_tty: true,
        stdout_tty: true,
        stderr_tty: true,
        ..env(vars)
    }
}

fn not_utf8() -> OsString {
    OsString::from_vec(vec![b'x', 0xff])
}

fn caller(flags: &IdentityFlags, env: &Env, claude_fallback: bool) -> Caller {
    resolve(&TOOL, flags, env, claude_fallback)
        .expect("the identity resolves")
        .expect("the tool has a human role")
}

fn role(flags: &IdentityFlags, env: &Env) -> (Role, RoleReason) {
    let caller = caller(flags, env, false);
    (caller.role, caller.role_reason)
}

#[test]
fn every_exit_code_appears_once_in_order() {
    let codes: Vec<u8> = EXIT_TABLE.iter().map(|row| row.code).collect();
    assert_eq!(codes, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
    for code in [0, 7] {
        assert!(EXIT_TABLE[code].names.is_empty(), "{code}");
    }
}

#[test]
fn every_category_has_a_row_that_lists_its_code() {
    let categories = [
        Category::Failure,
        Category::Usage,
        Category::NotFound,
        Category::Invalid,
        Category::Refused,
        Category::Conflict,
        Category::Storage,
        Category::Busy,
        Category::Unavailable,
    ];
    for category in categories {
        let row = EXIT_TABLE
            .iter()
            .find(|row| row.code == category.exit())
            .expect("a row for the exit status");
        assert!(row.names.contains(&category.code()), "{category:?}");
    }
    let names: usize = EXIT_TABLE.iter().map(|row| row.names.len()).sum();
    assert_eq!(names, categories.len(), "no row lists another name");
}

#[test]
fn status_exits() {
    assert_eq!(Status::Done.exit(), 0);
    assert_eq!(Status::TimedOut.exit(), 7);
    assert_eq!(Status::Findings.exit(), 1);
}

#[test]
fn each_role_step_wins_over_all_later_ones() {
    let flag = IdentityFlags {
        role: Some(Role::Agent),
        ..IdentityFlags::default()
    };
    let none = IdentityFlags::default();
    let everything = terminal(&[("T_ROLE", "human"), ("CLAUDECODE", "1")]);

    assert_eq!(role(&flag, &everything), (Role::Agent, RoleReason::Flag));
    assert_eq!(
        role(&none, &everything),
        (Role::Human, RoleReason::Variable)
    );
    assert_eq!(
        role(&none, &terminal(&[("CLAUDECODE", "1")])),
        (Role::Agent, RoleReason::Marker("CLAUDECODE"))
    );
    assert_eq!(
        role(&none, &terminal(&[])),
        (Role::Human, RoleReason::Terminal)
    );
    assert_eq!(role(&none, &env(&[])), (Role::Agent, RoleReason::Default));
}

#[test]
fn a_flag_or_a_variable_can_name_either_role() {
    let flag = IdentityFlags {
        role: Some(Role::Human),
        ..IdentityFlags::default()
    };
    assert_eq!(
        role(&flag, &env(&[("T_ROLE", "agent")])),
        (Role::Human, RoleReason::Flag)
    );
    assert_eq!(
        role(&IdentityFlags::default(), &terminal(&[("T_ROLE", "agent")])),
        (Role::Agent, RoleReason::Variable)
    );
}

#[test]
fn each_marker_makes_an_agent_and_the_first_in_the_list_is_named() {
    for marker in AGENT_MARKERS {
        assert_eq!(
            role(&IdentityFlags::default(), &terminal(&[(marker, "1")])),
            (Role::Agent, RoleReason::Marker(marker))
        );
    }
    let all = AGENT_MARKERS.map(|marker| (marker, "1"));
    assert_eq!(env(&all).marker(), Some(AGENT_MARKERS[0]));
    assert_eq!(env(&all[2..]).marker(), Some(AGENT_MARKERS[2]));
}

#[test]
fn a_terminal_on_only_one_of_input_and_output_gives_agent() {
    for (stdin_tty, stdout_tty) in [(true, false), (false, true)] {
        let env = Env {
            stdin_tty,
            stdout_tty,
            stderr_tty: true,
            ..Env::default()
        };
        assert_eq!(
            role(&IdentityFlags::default(), &env),
            (Role::Agent, RoleReason::Default)
        );
    }
}

#[test]
fn empty_values_count_as_unset() {
    let markers = AGENT_MARKERS.map(|marker| (marker, ""));
    let mut vars = markers.to_vec();
    vars.extend([
        ("T_ROLE", ""),
        ("T_AUTHOR", ""),
        ("T_SESSION", ""),
        ("CLAUDE_CODE_SESSION_ID", ""),
    ]);
    let flags = IdentityFlags {
        role: None,
        author: Some(String::new()),
        session: Some(String::new()),
    };
    assert_eq!(
        caller(&flags, &terminal(&vars), true),
        Caller {
            role: Role::Human,
            role_label: "human",
            role_reason: RoleReason::Terminal,
            author: "human".to_owned(),
            session: None,
            session_explicit: false,
        }
    );
}

#[test]
fn a_bad_role_variable_is_rejected() {
    let tool = ToolInfo {
        human_role: Some("reviewer"),
        ..TOOL
    };
    let error = resolve(
        &tool,
        &IdentityFlags::default(),
        &env(&[("T_ROLE", "human")]),
        false,
    )
    .unwrap_err();
    assert_eq!(error.category(), Category::Usage);
    assert_eq!(
        error.to_string(),
        r#"T_ROLE must be agent or reviewer, got "human""#
    );
    assert!(matches!(error, ResolveError::BadValue { .. }));
}

#[test]
fn the_human_role_takes_the_tool_name_for_it() {
    let tool = ToolInfo {
        human_role: Some("reviewer"),
        ..TOOL
    };
    let caller = resolve(
        &tool,
        &IdentityFlags::default(),
        &env(&[("T_ROLE", "reviewer")]),
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(caller.role, Role::Human);
    assert_eq!(caller.role_label, "reviewer");
    assert_eq!(caller.author, "reviewer");
    assert_eq!(Role::Agent.label(&tool), "agent");

    let unnamed = ToolInfo {
        human_role: None,
        ..TOOL
    };
    assert_eq!(Role::Human.label(&unnamed), "human");
}

#[test]
fn a_tool_with_no_human_role_has_no_caller() {
    let tool = ToolInfo {
        human_role: None,
        ..TOOL
    };
    let flags = IdentityFlags {
        role: Some(Role::Agent),
        ..IdentityFlags::default()
    };
    let resolved = resolve(&tool, &flags, &env(&[("T_ROLE", "nonsense")]), true).unwrap();
    assert_eq!(resolved, None);
}

#[test]
fn author_and_session_prefer_the_flag_then_the_variable() {
    let flags = IdentityFlags {
        role: None,
        author: Some("flag-author".to_owned()),
        session: Some("flag-session".to_owned()),
    };
    let env = env(&[
        ("T_AUTHOR", "var-author"),
        ("T_SESSION", "var-session"),
        ("CLAUDE_CODE_SESSION_ID", "claude-session"),
    ]);

    let stated = caller(&flags, &env, true);
    assert_eq!(stated.author, "flag-author");
    assert_eq!(stated.session.as_deref(), Some("flag-session"));
    assert!(stated.session_explicit);

    let variables = caller(&IdentityFlags::default(), &env, true);
    assert_eq!(variables.author, "var-author");
    assert_eq!(variables.session.as_deref(), Some("var-session"));
    assert!(variables.session_explicit);
}

#[test]
fn the_claude_session_is_used_only_with_the_fallback() {
    let env = env(&[("CLAUDE_CODE_SESSION_ID", "claude-session")]);

    let with = caller(&IdentityFlags::default(), &env, true);
    assert_eq!(with.session.as_deref(), Some("claude-session"));
    assert!(!with.session_explicit);
    assert_eq!(with.author, "agent");

    let without = caller(&IdentityFlags::default(), &env, false);
    assert_eq!(without.session, None);
    assert!(!without.session_explicit);
}

#[test]
fn a_value_that_is_not_utf8_is_visible_only_as_bytes() {
    let mut env = env(&[]);
    for name in ["T_ROLE", "T_AUTHOR", "T_SESSION", "CLAUDECODE"] {
        env.vars.insert(name.to_owned(), not_utf8());
    }
    assert_eq!(env.get("T_AUTHOR"), None);
    assert_eq!(env.get_os("T_AUTHOR"), Some(not_utf8().as_os_str()));

    let caller = caller(&IdentityFlags::default(), &env, false);
    assert_eq!(caller.role_reason, RoleReason::Marker("CLAUDECODE"));
    assert_eq!(caller.author, "agent");
    assert_eq!(caller.session, None);
}

#[test]
fn format_follows_the_design_cases() {
    let marker = ("CLAUDECODE", "1");
    let marked = FormatReason::Marker("CLAUDECODE");
    let piped_input = Env {
        stdin_tty: false,
        ..terminal(&[])
    };
    // (--json, environment, expected). Standard output is a terminal in each.
    let cases = [
        (true, terminal(&[]), (Format::Json, FormatReason::Flag)),
        (
            false,
            terminal(&[("T_FORMAT", "text"), marker]),
            (Format::Text, FormatReason::Variable),
        ),
        (false, terminal(&[marker]), (Format::Json, marked)),
        (
            false,
            terminal(&[("T_ROLE", "human"), marker]),
            (Format::Json, marked),
        ),
        (
            false,
            terminal(&[("T_ROLE", "agent")]),
            (Format::Text, FormatReason::Terminal),
        ),
        (false, piped_input, (Format::Text, FormatReason::Terminal)),
    ];
    for (json, env, expected) in cases {
        let decided = decide(json, false, &TOOL, &env, env.stdout_tty).unwrap();
        assert_eq!(decided, expected, "json: {json}, {env:?}");
    }
}

#[test]
fn a_format_flag_wins_over_a_bad_variable() {
    let env = env(&[("T_FORMAT", "yaml"), ("CLAUDECODE", "1")]);
    assert_eq!(
        decide(false, true, &TOOL, &env, false).unwrap(),
        (Format::Text, FormatReason::Flag)
    );
    assert_eq!(
        decide(true, false, &TOOL, &env, true).unwrap(),
        (Format::Json, FormatReason::Flag)
    );
}

#[test]
fn the_format_variable_can_ask_for_json() {
    assert_eq!(
        decide(false, false, &TOOL, &env(&[("T_FORMAT", "json")]), true).unwrap(),
        (Format::Json, FormatReason::Variable)
    );
}

#[test]
fn both_format_flags_are_rejected() {
    let error = decide(true, true, &TOOL, &env(&[]), true).unwrap_err();
    assert!(matches!(error, ResolveError::BothFormats));
    assert_eq!(error.category(), Category::Usage);
    assert_eq!(
        error.to_string(),
        "--json and --text cannot be used together"
    );
}

#[test]
fn a_bad_format_variable_is_rejected() {
    for value in ["yaml", "JSON"] {
        let error = decide(false, false, &TOOL, &env(&[("T_FORMAT", value)]), true).unwrap_err();
        assert_eq!(error.category(), Category::Usage);
        assert_eq!(
            error.to_string(),
            format!("T_FORMAT must be json or text, got {value:?}")
        );
    }
}

#[test]
fn a_format_variable_that_is_not_utf8_is_rejected() {
    let mut env = env(&[]);
    env.vars.insert("T_FORMAT".to_owned(), not_utf8());
    let error = decide(false, false, &TOOL, &env, true).unwrap_err();
    let ResolveError::BadValue {
        variable,
        value,
        expected,
    } = error
    else {
        panic!("expected BadValue, got {error:?}");
    };
    assert_eq!(variable, "T_FORMAT");
    assert_eq!(value, "x\u{fffd}");
    assert_eq!(expected, "json or text");
}

#[test]
fn no_terminal_and_nothing_stated_gives_json() {
    assert_eq!(
        decide(false, false, &TOOL, &env(&[("T_FORMAT", "")]), false).unwrap(),
        (Format::Json, FormatReason::NotTerminal)
    );
}

#[test]
fn empty_diagnostics_are_an_empty_result() {
    let empty = Diagnostics::default();
    assert_eq!(empty.json().unwrap(), "{}");
    assert_eq!(empty.text(&PLAIN), "");
    assert_eq!(empty.raw(), None);
    assert_eq!(empty.status(), Status::Done);
    assert!(empty.warnings().is_empty());
}

#[test]
fn problems_make_diagnostics_findings() {
    let broken = Diagnostics {
        problems: vec!["x".to_owned()],
        ..Diagnostics::default()
    };
    assert_eq!(broken.status(), Status::Findings);
    assert_eq!(broken.status().exit(), 1);
    assert_eq!(broken.json().unwrap(), r#"{"problems":["x"]}"#);
    assert_eq!(broken.text(&PLAIN), "problem: x");
    assert_eq!(Diagnostics::default().status(), Status::Done);
}

fn filled() -> Diagnostics {
    Diagnostics {
        role: Some(RoleReport {
            role: "agent",
            reason: RoleReason::Marker("AI_AGENT"),
        }),
        format: Some(FormatReport {
            format: Format::Json,
            reason: FormatReason::NotTerminal,
        }),
        database: Some(DatabaseReport {
            path: "/data/t/t.db".to_owned(),
            schema_version: Some(3),
            supported: 4,
            problem: Some("needs a migration".to_owned()),
        }),
        config: Some(PathReport {
            path: "/cfg/t/config.toml".to_owned(),
        }),
        cache: Some(PathReport {
            path: "/cache/t".to_owned(),
        }),
        scope: Some(ScopeReport {
            kind: "worktree",
            root: Some("/src/t".to_owned()),
            worktree: Some("/src/t-fix".to_owned()),
        }),
        server: Some(ServerReport::Running {
            address: "127.0.0.1:80".to_owned(),
            version: None,
            pid: Some(42),
        }),
        problems: vec![
            "ffmpeg is missing".to_owned(),
            "no browser found".to_owned(),
        ],
        tool_fields: [
            ("zone".to_owned(), json!("a")),
            ("extra".to_owned(), json!({"count": 2, "items": [1, 2]})),
        ]
        .into(),
    }
}

#[test]
fn filled_diagnostics_serialize_with_tool_fields_at_the_top_level() {
    let value: serde_json::Value = serde_json::from_str(&filled().json().unwrap()).unwrap();
    assert_eq!(
        value,
        json!({
            "role": {"role": "agent", "reason": {"marker": "AI_AGENT"}},
            "format": {"format": "json", "reason": "not_terminal"},
            "database": {
                "path": "/data/t/t.db",
                "schema_version": 3,
                "supported": 4,
                "problem": "needs a migration"
            },
            "config": {"path": "/cfg/t/config.toml"},
            "cache": {"path": "/cache/t"},
            "scope": {"kind": "worktree", "root": "/src/t", "worktree": "/src/t-fix"},
            "server": {
                "state": "running",
                "address": "127.0.0.1:80",
                "version": null,
                "pid": 42
            },
            "problems": ["ffmpeg is missing", "no browser found"],
            "zone": "a",
            "extra": {"count": 2, "items": [1, 2]}
        })
    );
}

#[test]
fn filled_diagnostics_render_one_line_per_part_then_per_tool_field() {
    assert_eq!(
        filled().text(&PLAIN),
        [
            "role: agent (marker AI_AGENT)",
            "format: json (not_terminal)",
            "database: /data/t/t.db (schema 3 of 4, needs a migration)",
            "config: /cfg/t/config.toml",
            "cache: /cache/t",
            "scope: worktree /src/t-fix of /src/t",
            "server: running at 127.0.0.1:80, version unknown, pid 42",
            r#"extra: {"count":2,"items":[1,2]}"#,
            r#"zone: "a""#,
            "problem: ffmpeg is missing",
            "problem: no browser found",
        ]
        .join("\n")
    );
    assert_eq!(filled().text(&Style { color: true }), filled().text(&PLAIN));
}

#[test]
fn diagnostics_render_the_other_forms_of_each_line() {
    let database = Diagnostics {
        database: Some(DatabaseReport {
            path: "t.db".to_owned(),
            schema_version: None,
            supported: 4,
            problem: None,
        }),
        ..Diagnostics::default()
    };
    assert_eq!(
        database.text(&PLAIN),
        "database: t.db (schema unknown of 4)"
    );

    for (kind, root, line) in [
        ("none", None, "scope: none"),
        ("checkout", Some("/src/t"), "scope: checkout /src/t"),
    ] {
        let scope = Diagnostics {
            scope: Some(ScopeReport {
                kind,
                root: root.map(str::to_owned),
                worktree: None,
            }),
            ..Diagnostics::default()
        };
        assert_eq!(scope.text(&PLAIN), line);
    }

    let servers = [
        (
            ServerReport::NotRunning,
            json!({"state": "not_running"}),
            "server: not running",
        ),
        (
            ServerReport::Running {
                address: "a".to_owned(),
                version: Some("2".to_owned()),
                pid: None,
            },
            json!({"state": "running", "address": "a", "version": "2", "pid": null}),
            "server: running at a, version 2, pid unknown",
        ),
        (
            ServerReport::Unreachable {
                problem: "refused".to_owned(),
            },
            json!({"state": "unreachable", "problem": "refused"}),
            "server: unreachable: refused",
        ),
    ];
    for (server, value, line) in servers {
        assert_eq!(serde_json::to_value(&server).unwrap(), value);
        let diagnostics = Diagnostics {
            server: Some(server),
            ..Diagnostics::default()
        };
        assert_eq!(diagnostics.text(&PLAIN), line);
    }
}

#[test]
fn identity_types_serialize_in_snake_case() {
    let caller = caller(&IdentityFlags::default(), &env(&[]), false);
    assert_eq!(
        serde_json::to_value(caller).unwrap(),
        json!({
            "role": "agent",
            "role_label": "agent",
            "role_reason": "default",
            "author": "agent",
            "session": null,
            "session_explicit": false
        })
    );
    assert_eq!(
        serde_json::to_value(RoleReason::Marker("CLAUDECODE")).unwrap(),
        json!({"marker": "CLAUDECODE"})
    );
}
