//! A tool's own flags, whose value can also come from `<PREFIX>_<NAME>` read
//! through `Env`.
//!
//! The prefixes are ones no real environment sets, so the caller's variables
//! cannot change a result.

use std::ffi::OsString;
use std::net::{IpAddr, Ipv4Addr};
#[cfg(unix)]
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use belay_cli::{EnvFlag, env_flag, stated, stated_with, variable};
use belay_core::{Categorize, Category, Env, ErrorBody, ToolInfo};
use clap::{Arg, Command};

env_flag!(Port, "port", "PORT");
env_flag!(Bind, "bind", "BIND");
env_flag!(Url, "url", "URL");
env_flag!(DbName, "db-name", "DB_NAME");

const TOOL: ToolInfo = ToolInfo {
    name: "tool",
    env_prefix: "BELAYT_FLAG",
    human_role: None,
    version: "0",
};

fn env(pairs: &[(&str, &str)]) -> Env {
    Env {
        vars: pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), OsString::from(*value)))
            .collect(),
        ..Env::default()
    }
}

/// One flag of each type, as a command declares it.
fn command() -> Command {
    Command::new("tool")
        .arg(
            Arg::new("port")
                .long("port")
                .value_name("PORT")
                .value_parser(clap::value_parser!(u16)),
        )
        .arg(
            Arg::new("bind")
                .long("bind")
                .value_name("BIND")
                .value_parser(clap::value_parser!(IpAddr)),
        )
        .arg(Arg::new("url").long("url").value_name("URL"))
}

/// What the command line gave for `flag`, or `None` when it did not give it.
fn given<V>(args: &[&str], flag: &str) -> Option<V>
where
    V: Clone + Send + Sync + 'static,
{
    command()
        .try_get_matches_from(["tool"].into_iter().chain(args.iter().copied()))
        .unwrap_or_else(|e| panic!("{args:?}: {e}"))
        .get_one::<V>(flag)
        .cloned()
}

#[test]
fn the_command_line_outranks_the_variable() {
    let variable = env(&[("BELAYT_FLAG_PORT", "9001")]);
    // Given on the command line, so the variable plays no part.
    assert_eq!(
        stated::<Port, u16>(given(&["--port", "7878"], "port"), &TOOL, &variable).unwrap(),
        Some(7878)
    );
    // Not given, so the variable answers.
    assert_eq!(
        stated::<Port, u16>(given(&[], "port"), &TOOL, &variable).unwrap(),
        Some(9001)
    );
    // Neither did.
    assert_eq!(
        stated::<Port, u16>(None, &TOOL, &Env::default()).unwrap(),
        None
    );
}

#[test]
fn an_empty_variable_is_unset() {
    // This is what `clap`'s own `env` gets wrong: it parses the empty string.
    let empty = env(&[("BELAYT_FLAG_PORT", "")]);
    assert_eq!(stated::<Port, u16>(None, &TOOL, &empty).unwrap(), None);
    // An empty value on the command line is the caller's own statement, so it
    // reaches the tool and outranks the variable.
    assert_eq!(
        stated::<Url, String>(Some(String::new()), &TOOL, &empty).unwrap(),
        Some(String::new())
    );
}

#[test]
fn a_value_is_parsed_as_the_type_says() {
    assert_eq!(
        stated::<Port, u16>(None, &TOOL, &env(&[("BELAYT_FLAG_PORT", "0")])).unwrap(),
        Some(0)
    );
    assert_eq!(
        stated::<Bind, IpAddr>(None, &TOOL, &env(&[("BELAYT_FLAG_BIND", "127.0.0.1")])).unwrap(),
        Some(IpAddr::V4(Ipv4Addr::LOCALHOST))
    );
    assert_eq!(
        stated::<Url, String>(
            None,
            &TOOL,
            &env(&[("BELAYT_FLAG_URL", "https://example.test/a")])
        )
        .unwrap(),
        Some("https://example.test/a".to_owned())
    );
    // A path keeps the bytes the system holds.
    let mut path = Env::default();
    path.vars
        .insert("BELAYT_FLAG_DB_NAME".into(), OsString::from("/srv/tool.db"));
    assert_eq!(
        stated::<DbName, PathBuf>(None, &TOOL, &path).unwrap(),
        Some(PathBuf::from("/srv/tool.db"))
    );
}

#[test]
fn a_value_that_cannot_be_parsed_names_its_variable() {
    let error = stated::<Port, u16>(None, &TOOL, &env(&[("BELAYT_FLAG_PORT", "not-a-port")]))
        .expect_err("a word is not a port");
    assert_eq!(error.variable, "BELAYT_FLAG_PORT");
    assert_eq!(error.category(), Category::Usage);
    assert_eq!(
        ErrorBody::new(&error).message,
        "BELAYT_FLAG_PORT: the value \"not-a-port\" is not valid: invalid digit found in string"
    );
    // Out of range is refused too, so a variable cannot widen the type.
    let error = stated::<Port, u16>(None, &TOOL, &env(&[("BELAYT_FLAG_PORT", "70000")]))
        .expect_err("70000 is not a u16");
    assert!(
        ErrorBody::new(&error)
            .message
            .starts_with("BELAYT_FLAG_PORT: the value \"70000\" is not valid: "),
        "{error:?}"
    );
}

#[test]
fn a_variable_that_is_not_utf8_is_refused() {
    let mut source = Env::default();
    source
        .vars
        .insert("BELAYT_FLAG_URL".into(), OsString::from_vec(vec![0xff_u8]));
    let error = stated::<Url, String>(None, &TOOL, &source).expect_err("bytes are not text");
    assert_eq!(
        ErrorBody::new(&error).message,
        "BELAYT_FLAG_URL: the value is not valid UTF-8"
    );
    assert_eq!(error.category(), Category::Usage);
}

#[test]
fn a_parser_of_the_tool_reads_the_variable() {
    let parse = |text: &str| match text {
        "on" => Ok(true),
        _ => Err("say on".to_owned()),
    };
    let on = env(&[("BELAYT_FLAG_URL", "on")]);
    assert_eq!(
        stated_with::<Url, _, _>(None, &TOOL, &on, parse).unwrap(),
        Some(true)
    );
    let off = env(&[("BELAYT_FLAG_URL", "off")]);
    let error = stated_with::<Url, _, _>(None, &TOOL, &off, parse).unwrap_err();
    assert_eq!(
        ErrorBody::new(&error).message,
        "BELAYT_FLAG_URL: the value \"off\" is not valid: say on"
    );
    let mut bytes = Env::default();
    bytes
        .vars
        .insert("BELAYT_FLAG_URL".into(), OsString::from_vec(vec![0xff_u8]));
    let error = stated_with::<Url, _, _>(None, &TOOL, &bytes, parse).unwrap_err();
    assert_eq!(error.category(), Category::Usage);
}

#[test]
fn the_variable_is_named_from_the_tools_prefix() {
    assert_eq!(variable::<Port>(&TOOL), "BELAYT_FLAG_PORT");
    assert_eq!(variable::<DbName>(&TOOL), "BELAYT_FLAG_DB_NAME");
    let other = ToolInfo {
        env_prefix: "OTHERTHING",
        ..TOOL
    };
    assert_eq!(variable::<Port>(&other), "OTHERTHING_PORT");
}

/// A marker whose name belongs to a shared flag.
struct Shared;

impl EnvFlag for Shared {
    const NAME: &'static str = "json";
    const SUFFIX: &'static str = "JSON";
}

#[test]
#[should_panic(expected = "is the name of a shared flag")]
fn a_shared_flag_name_is_refused() {
    let _ = variable::<Shared>(&TOOL);
}
