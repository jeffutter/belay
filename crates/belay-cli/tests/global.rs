//! The shared flags, with and without a human role.
//!
//! The prefixes are ones no real environment sets, so the caller's variables
//! cannot change a result.

use std::path::PathBuf;

use belay_cli::{GlobalFlags, Globals, MIB, SharedArgs, TextArg, text_name};
use belay_core::{IdentityFlags, Role};
use clap::error::ErrorKind;
use clap::parser::ValueSource;
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};

mod with_human {
    const TOOL: belay_core::ToolInfo = belay_core::ToolInfo {
        name: "belayt",
        env_prefix: "BELAYT",
        human_role: Some("human"),
        version: "0",
    };

    belay_cli::global_args!(TOOL);
}

mod solo {
    const TOOL: belay_core::ToolInfo = belay_core::ToolInfo {
        name: "belayt",
        env_prefix: "BELAYT_SOLO",
        human_role: None,
        version: "0",
    };

    belay_cli::global_args!(TOOL);
}

mod reviewed {
    const TOOL: belay_core::ToolInfo = belay_core::ToolInfo {
        name: "belayt",
        env_prefix: "BELAYT_REVIEW",
        human_role: Some("reviewer"),
        version: "0",
    };

    belay_cli::global_args!(TOOL,);
}

text_name!(Note, "note", "NOTE", "Note text", MIB);

#[derive(Parser, Debug)]
#[command(name = "tool")]
struct Cli<T: GlobalFlags + std::fmt::Debug + Clone + Send + Sync + 'static> {
    #[command(flatten)]
    global: SharedArgs<T>,
    #[command(subcommand)]
    command: Top,
}

#[derive(Subcommand, Debug)]
enum Top {
    Show(Show),
    #[command(subcommand)]
    Group(Group),
}

#[derive(Args, Debug)]
struct Show {
    #[command(flatten)]
    note: TextArg<Note>,
}

#[derive(Subcommand, Debug)]
enum Group {
    Add,
}

type Human = with_human::GlobalTool;
type Solo = solo::GlobalTool;
type Reviewed = reviewed::GlobalTool;

fn parse<T>(argv: &[&str]) -> Result<Globals, ErrorKind>
where
    T: GlobalFlags + std::fmt::Debug + Clone + Send + Sync + 'static,
{
    Cli::<T>::try_parse_from(std::iter::once("tool").chain(argv.iter().copied()))
        .map(|cli| cli.global.values())
        .map_err(|error| error.kind())
}

const ALL_FLAGS: [&str; 9] = [
    "--db",
    "file.db",
    "--role",
    "agent",
    "--author",
    "ada",
    "--session",
    "s1",
    "--json",
];

#[test]
fn a_human_role_gives_all_six_flags_at_every_level() {
    let expected = Globals {
        db: Some(PathBuf::from("file.db")),
        json: true,
        text: false,
        identity: Some(IdentityFlags {
            role: Some(Role::Agent),
            author: Some("ada".into()),
            session: Some("s1".into()),
        }),
    };
    for command in [&["show"][..], &["group", "add"]] {
        let before = [&ALL_FLAGS[..], command].concat();
        let after = [command, &ALL_FLAGS[..]].concat();
        assert_eq!(parse::<Human>(&before), Ok(expected.clone()), "{before:?}");
        assert_eq!(parse::<Human>(&after), Ok(expected.clone()), "{after:?}");
    }
    let text = parse::<Human>(&["show", "--text"]).unwrap();
    assert!(text.text && !text.json);
}

#[test]
fn nothing_given_leaves_the_identity_unstated() {
    assert_eq!(
        parse::<Human>(&["show"]),
        Ok(Globals {
            identity: Some(IdentityFlags::default()),
            ..Globals::default()
        })
    );
    assert_eq!(parse::<Solo>(&["show"]), Ok(Globals::default()));
}

#[test]
fn without_a_human_role_there_are_no_identity_flags() {
    let db = Some(PathBuf::from("file.db"));
    assert_eq!(
        parse::<Solo>(&["--db", "file.db", "group", "add", "--json"]),
        Ok(Globals {
            db: db.clone(),
            json: true,
            ..Globals::default()
        })
    );
    assert_eq!(
        parse::<Solo>(&["--text", "show", "--db", "file.db"]),
        Ok(Globals {
            db,
            text: true,
            ..Globals::default()
        })
    );
    for flag in ["--role", "--author", "--session"] {
        for argv in [[flag, "agent", "show"], ["show", flag, "agent"]] {
            assert_eq!(
                parse::<Solo>(&argv),
                Err(ErrorKind::UnknownArgument),
                "{argv:?}"
            );
        }
    }
}

fn role<T>(value: &str) -> Result<Option<Role>, ErrorKind>
where
    T: GlobalFlags + std::fmt::Debug + Clone + Send + Sync + 'static,
{
    parse::<T>(&["show", "--role", value]).map(|globals| globals.identity.unwrap().role)
}

#[test]
fn the_role_values_are_agent_and_the_human_name() {
    assert_eq!(role::<Human>("agent"), Ok(Some(Role::Agent)));
    assert_eq!(role::<Human>("human"), Ok(Some(Role::Human)));
    assert_eq!(role::<Reviewed>("agent"), Ok(Some(Role::Agent)));
    assert_eq!(role::<Reviewed>("reviewer"), Ok(Some(Role::Human)));
    assert_eq!(role::<Reviewed>("human"), Err(ErrorKind::InvalidValue));
    for value in ["reviewer", "robot", "Agent", "HUMAN", ""] {
        assert_eq!(
            role::<Human>(value),
            Err(ErrorKind::InvalidValue),
            "{value:?}"
        );
    }
}

#[test]
fn json_with_text_is_a_conflict_at_any_levels() {
    let lines: [&[&str]; 10] = [
        &["--json", "--text", "show"],
        &["--text", "--json", "show"],
        &["show", "--json", "--text"],
        &["show", "--text", "--json"],
        &["--json", "show", "--text"],
        &["--text", "show", "--json"],
        &["--json", "group", "add", "--text"],
        &["--text", "group", "add", "--json"],
        &["group", "--json", "add", "--text"],
        &["group", "--text", "add", "--json"],
    ];
    for argv in lines {
        let conflict = Err(ErrorKind::ArgumentConflict);
        assert_eq!(parse::<Human>(argv), conflict, "{argv:?}");
        assert_eq!(parse::<Solo>(argv), conflict, "{argv:?}");
    }
}

#[test]
fn one_format_flag_can_repeat_across_levels() {
    let globals = parse::<Human>(&["--json", "show", "--json"]).unwrap();
    assert!(globals.json && !globals.text);
}

#[test]
fn an_update_replaces_only_what_it_gives() {
    let mut cli =
        Cli::<Human>::try_parse_from(["tool", "--db", "a.db", "--json", "--author", "ada", "show"])
            .unwrap();
    cli.try_update_from(["tool", "show", "--text", "--session", "s2"])
        .unwrap();
    assert_eq!(
        cli.global.values(),
        Globals {
            db: Some(PathBuf::from("a.db")),
            json: false,
            text: true,
            identity: Some(IdentityFlags {
                role: None,
                author: Some("ada".into()),
                session: Some("s2".into()),
            }),
        }
    );
}

#[test]
fn help_names_each_environment_variable() {
    let mut command = Cli::<Human>::command();
    command.build();
    let root = command.render_long_help().to_string();
    let leaf = command
        .find_subcommand_mut("group")
        .and_then(|group| group.find_subcommand_mut("add"))
        .unwrap()
        .render_long_help()
        .to_string();
    for help in [root, leaf] {
        for variable in ["DB", "FORMAT", "ROLE", "AUTHOR", "SESSION"] {
            let name = format!("BELAYT_{variable}");
            assert!(help.contains(&name), "{name} is not in:\n{help}");
        }
    }
}

#[test]
fn the_valued_flags_leave_their_variables_to_belay_and_have_no_default() {
    let command = Cli::<Human>::command();
    for id in ["db", "role", "author", "session"] {
        let arg = command
            .get_arguments()
            .find(|arg| arg.get_id() == id)
            .unwrap();
        // `clap` would reject an empty value, where belay treats it as unset.
        assert!(arg.get_env().is_none(), "{id}");
        assert!(arg.get_default_values().is_empty(), "{id}");
    }
}

#[test]
fn the_commands_are_well_formed() {
    Cli::<Human>::command().debug_assert();
    Cli::<Solo>::command().debug_assert();
    Cli::<Reviewed>::command().debug_assert();
}

#[test]
fn a_text_argument_sits_beside_the_shared_flags() {
    let cli = Cli::<Human>::try_parse_from(["tool", "--text", "show", "--note", "hello"]).unwrap();
    assert!(cli.global.values().text);
    let Top::Show(show) = cli.command else {
        panic!("not `show`");
    };
    let note = show.note.resolve(&mut belay_cli::Input::stdin()).unwrap();
    assert_eq!(note.as_deref(), Some("hello"));
}

/// Flags whose variable the tests replace with one that cargo sets for every
/// test, so that a variable supplies a value without the test setting one.
const SUPPLIED: [(&str, &str); 3] = [
    ("db", "CARGO_MANIFEST_DIR"),
    ("author", "CARGO_PKG_NAME"),
    ("session", "CARGO_PKG_NAME"),
];

/// The values of `argv` when the variables of [`SUPPLIED`] are set.
fn parse_with_variables(argv: &[&str]) -> Globals {
    let command = SUPPLIED
        .into_iter()
        .fold(Cli::<Human>::command(), |command, (id, variable)| {
            command.mut_arg(id, |arg| arg.env(variable))
        });
    let matches = command
        .try_get_matches_from(std::iter::once("tool").chain(argv.iter().copied()))
        .unwrap();
    Cli::<Human>::from_arg_matches(&matches)
        .unwrap()
        .global
        .values()
}

#[test]
fn a_value_that_only_a_variable_gives_is_not_reported() {
    // The premise: `clap` itself does take each variable.
    let matches = Cli::<Human>::command()
        .mut_arg("db", |arg| arg.env("CARGO_MANIFEST_DIR"))
        .try_get_matches_from(["tool", "show"])
        .unwrap();
    assert_eq!(matches.value_source("db"), Some(ValueSource::EnvVariable));

    for argv in [&["show"][..], &["group", "add"]] {
        assert_eq!(
            parse_with_variables(argv),
            Globals {
                identity: Some(IdentityFlags::default()),
                ..Globals::default()
            },
            "{argv:?}"
        );
    }
}

#[test]
fn the_command_line_beats_a_variable_at_any_level() {
    let flags = ["--db", "file.db", "--author", "ada", "--session", "s1"];
    let expected = Globals {
        db: Some(PathBuf::from("file.db")),
        identity: Some(IdentityFlags {
            role: None,
            author: Some("ada".into()),
            session: Some("s1".into()),
        }),
        ..Globals::default()
    };
    for command in [&["show"][..], &["group", "add"]] {
        let before = [&flags[..], command].concat();
        let after = [command, &flags[..]].concat();
        assert_eq!(parse_with_variables(&before), expected, "{before:?}");
        assert_eq!(parse_with_variables(&after), expected, "{after:?}");
    }
}
