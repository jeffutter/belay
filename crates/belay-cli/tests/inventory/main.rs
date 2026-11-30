//! The drop test: every command of the ported tools, defined with belay's types,
//! parsed against the cases in `cases.json`.
//!
//! A case states what the new definition does with one command line. Where that
//! differs from the pinned tool, `differs` names the allowed difference. No
//! environment variable of the caller reaches a parse.

mod cairn;
mod scree;

use std::collections::BTreeSet;
use std::fs;
use std::io::Cursor;
use std::iter;
use std::path::{Path, PathBuf};

use belay_cli::{Input, MIB, Source, TextError};
use belay_core::{CommandSpec, Role, RolesAllowed};
use clap::builder::Resettable;
use clap::error::ErrorKind;
use clap::{ArgMatches, FromArgMatches};
use serde::Deserialize;

use crate::scree::{Command, CommentCommand, CriteriaCommand, DecisionCommand, NewStatus, Status};

/// One inventory tree.
struct Tool {
    name: &'static str,
    command: fn() -> clap::Command,
    specs: fn() -> Vec<CommandSpec>,
    /// Builds the typed command, which checks what `clap` alone does not.
    typed: fn(&ArgMatches) -> Result<(), clap::Error>,
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "scree",
        command: scree::command,
        specs: scree::specs,
        typed: |matches| scree::Cli::from_arg_matches(matches).map(drop),
    },
    Tool {
        name: "cairn",
        command: cairn::command,
        specs: cairn::specs,
        typed: |matches| cairn::Cli::from_arg_matches(matches).map(drop),
    },
];

fn tool(name: &str) -> &'static Tool {
    TOOLS
        .iter()
        .find(|tool| tool.name == name)
        .unwrap_or_else(|| panic!("unknown tool `{name}`"))
}

/// One line of `cases.json`, which `scripts/check-inventory.sh` also reads.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    tool: String,
    argv: Vec<String>,
    expect: Expect,
    /// The `clap` error kind of a rejected line.
    error: Option<String>,
    /// Why the pinned tool does something else.
    differs: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Expect {
    Accept,
    Reject,
}

/// The differences from the pinned tools that the phase 1 plan allows.
const DIFFERENCES: [&str; 9] = [
    "file-flag",
    "hyphen",
    "project-none",
    "json-text",
    "role-default",
    "terminal",
    "empty-stdin",
    "empty-path",
    "wording",
];

fn cases() -> Vec<Case> {
    serde_json::from_str(include_str!("cases.json")).expect("cases.json matches the schema")
}

/// Removes every environment variable from the tree, so that no `SCREE_*` or
/// `CAIRN_*` variable of this process reaches a parse. `Arg::env` reads the
/// variable when it is called, and a reset discards the value.
fn without_env(command: clap::Command) -> clap::Command {
    command
        .mut_args(|arg| arg.env(Resettable::Reset))
        .mut_subcommands(without_env)
}

fn parse<S: AsRef<str>>(tool: &Tool, argv: &[S]) -> Result<ArgMatches, clap::Error> {
    let line = iter::once(tool.name).chain(argv.iter().map(AsRef::as_ref));
    let matches = without_env((tool.command)()).try_get_matches_from(line)?;
    // Help, version and parse errors return above, with no command to build.
    (tool.typed)(&matches)?;
    Ok(matches)
}

/// What is wrong with the outcome of one case, if anything.
fn check(case: &Case) -> Option<String> {
    let outcome = match parse(tool(&case.tool), &case.argv) {
        Ok(_) => None,
        Err(error) => match error.kind() {
            ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => None,
            kind => Some(format!("{kind:?}")),
        },
    };
    let expected = match (case.expect, &case.error) {
        (Expect::Accept, None) => None,
        (Expect::Reject, Some(error)) => Some(error.clone()),
        (Expect::Accept, Some(_)) => return Some("an accepted case takes no `error`".into()),
        (Expect::Reject, None) => return Some("a rejected case needs an `error`".into()),
    };
    if let Some(key) = &case.differs
        && !DIFFERENCES.contains(&key.as_str())
    {
        return Some(format!("`{key}` is not an allowed difference"));
    }
    (outcome != expected).then(|| format!("expected {expected:?}, got {outcome:?}"))
}

#[test]
fn every_case_parses_as_stated() {
    let failures: Vec<_> = cases()
        .iter()
        .filter_map(|case| {
            check(case).map(|problem| format!("{} {:?}: {problem}", case.tool, case.argv))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn no_variable_stays_on_a_tree() {
    fn check(command: &clap::Command) {
        for arg in command.get_arguments() {
            assert_eq!(
                arg.get_env(),
                None,
                "{} {}",
                command.get_name(),
                arg.get_id()
            );
        }
        command.get_subcommands().for_each(check);
    }
    for tool in TOOLS {
        check(&without_env((tool.command)()));
    }
}

#[test]
fn each_tree_passes_clap_debug_assert() {
    for tool in TOOLS {
        (tool.command)().debug_assert();
    }
}

#[test]
fn file_flag_help_does_not_repeat_the_inline_help() {
    fn check(command: &clap::Command, pairs: &mut usize) {
        let help = |id: &str| {
            command
                .get_arguments()
                .find(|arg| arg.get_id() == id)
                .map(|arg| {
                    arg.get_help()
                        .expect("a text argument has help")
                        .to_string()
                })
        };
        for arg in command.get_arguments() {
            let id = arg.get_id().as_str();
            let Some(name) = id.strip_suffix("_file") else {
                continue;
            };
            let Some(inline) = help(&format!("{name}_inline")) else {
                continue;
            };
            let file = help(id).expect("the argument is on this command");
            let context = format!("{} {id}: {file}", command.get_name());
            assert!(!file.contains(&inline), "{context}");
            assert_eq!(file.matches("stdin").count(), 1, "{context}");
            *pairs += 1;
        }
        for child in command.get_subcommands() {
            check(child, pairs);
        }
    }
    let mut pairs = 0;
    check(&scree::command(), &mut pairs);
    assert!(pairs > 0, "no text argument has a file flag");
}

/// The paths of the commands below `command` that can run.
fn runnable(command: &clap::Command, parent: &[String], paths: &mut BTreeSet<Vec<String>>) {
    for child in command.get_subcommands() {
        if child.get_name() == "help" {
            continue;
        }
        let mut path = parent.to_vec();
        path.push(child.get_name().to_owned());
        if !child.has_subcommands() || !child.is_subcommand_required_set() {
            paths.insert(path.clone());
        }
        runnable(child, &path, paths);
    }
}

/// The path of the subcommands that `matches` chose.
fn chosen(mut matches: &ArgMatches) -> Vec<String> {
    let mut path = Vec::new();
    while let Some((name, below)) = matches.subcommand() {
        path.push(name.to_owned());
        matches = below;
    }
    path
}

/// Where the records, the command tree and the cases of one tool disagree: the
/// records must name the runnable commands, each once, and each recorded
/// command needs an accepted line that the pinned tool accepts too.
fn coverage(tool: &Tool, specs: &[CommandSpec], cases: &[Case]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut recorded = BTreeSet::new();
    for spec in specs {
        let path: Vec<String> = spec.path.iter().map(|&name| name.to_owned()).collect();
        if !recorded.insert(path) {
            problems.push(format!("{:?} has two records", spec.path));
        }
    }
    let mut tree = BTreeSet::new();
    runnable(&(tool.command)(), &[], &mut tree);
    for path in tree.difference(&recorded) {
        problems.push(format!("{path:?} has no record"));
    }
    for path in recorded.difference(&tree) {
        problems.push(format!("{path:?} is recorded but is not in the tree"));
    }
    // Help and version results are errors here, so they cover nothing.
    let accepted: BTreeSet<_> = cases
        .iter()
        .filter(|case| case.tool == tool.name)
        .filter(|case| case.expect == Expect::Accept && case.differs.is_none())
        .filter_map(|case| parse(tool, &case.argv).ok())
        .map(|matches| chosen(&matches))
        .collect();
    for path in recorded.difference(&accepted) {
        problems.push(format!("{path:?} has no accept case"));
    }
    problems
}

#[test]
fn records_tree_and_cases_agree() {
    let cases = cases();
    for tool in TOOLS {
        let problems = coverage(tool, &(tool.specs)(), &cases);
        assert!(problems.is_empty(), "{}: {problems:#?}", tool.name);
    }
}

#[test]
fn coverage_reports_a_command_without_an_accept_case() {
    let scree = tool("scree");
    let mut cases = cases();
    cases.retain(|case| case.argv.first().is_none_or(|first| first != "tui"));
    // Neither a help result nor a case with a difference covers a command.
    for (argv, differs) in [
        (["tui", "--help"], None),
        (["tui", "--json"], Some("wording")),
    ] {
        cases.push(Case {
            tool: "scree".into(),
            argv: argv.map(String::from).to_vec(),
            expect: Expect::Accept,
            error: None,
            differs: differs.map(String::from),
        });
    }
    assert_eq!(
        coverage(scree, &(scree.specs)(), &cases),
        [r#"["tui"] has no accept case"#]
    );
}

#[test]
fn coverage_reports_records_that_differ_from_the_tree() {
    let scree = tool("scree");
    let cases = cases();

    let mut extra = (scree.specs)();
    let mut spec = extra[0].clone();
    spec.path = vec!["nothing"];
    extra.push(spec);
    assert_eq!(
        coverage(scree, &extra, &cases),
        [
            r#"["nothing"] is recorded but is not in the tree"#,
            r#"["nothing"] has no accept case"#,
        ]
    );

    let mut missing = (scree.specs)();
    missing.retain(|spec| spec.path != ["web", "status"]);
    assert_eq!(
        coverage(scree, &missing, &cases),
        [r#"["web", "status"] has no record"#]
    );

    let mut twice = (scree.specs)();
    twice.push(twice[0].clone());
    assert_eq!(
        coverage(scree, &twice, &cases),
        [r#"["add"] has two records"#]
    );
}

/// The scree record table of the phase 1 plan: the commands of each row and the
/// row's keys.
const SCREE_RECORDS: &[(&str, &str)] = &[
    ("show, web status", "reads"),
    ("export", "reads dir"),
    (
        "edit, ready, draft, reorder, release, abandon, reopen, criteria add, criteria rm, \
         check, uncheck, dep add, dep rm, comment add, comment rm, comment edit, decision add",
        "writes",
    ),
    (
        "add, list, graph, streams, start, next, move, done, link, decisions, decision link, \
         decision unlink, decision supersede, import",
        "writes dir",
    ),
    ("decision answer", "writes dir human_only"),
    ("project relink, sweep", "writes dir hidden"),
    ("archive, unarchive", "writes hidden"),
    ("tui", "local dir"),
    ("web", "local"),
    ("skill", "local dir hidden"),
];

/// The cairn record table of the phase 1 plan, as [`SCREE_RECORDS`].
const CAIRN_RECORDS: &[(&str, &str)] = &[
    ("view, status, outline, embeds", "reads"),
    ("list, comment list", "reads dir"),
    ("get, submit, edit", "writes dir"),
    (
        "comment add, comment resolve, comment reopen, delete",
        "writes",
    ),
    ("serve", "local hidden"),
    ("skill", "local dir hidden"),
];

/// Compares records with a table of the plan. No command is offered over MCP.
fn assert_records(specs: Vec<CommandSpec>, table: &[(&str, &str)], count: usize) {
    let mut expected = Vec::new();
    for (commands, keys) in table {
        let keys: Vec<_> = keys.split(' ').collect();
        let has = |key| keys.contains(&key);
        for command in commands.split(", ") {
            expected.push((
                command.to_owned(),
                false,
                if has("human_only") {
                    RolesAllowed::HumanOnly
                } else {
                    RolesAllowed::Any
                },
                has("dir"),
                has("writes"),
                !has("hidden"),
                has("local"),
            ));
        }
    }
    let mut actual: Vec<_> = specs
        .into_iter()
        .map(|spec| {
            (
                spec.path.join(" "),
                spec.mcp,
                spec.roles,
                spec.needs_dir,
                spec.writes,
                spec.in_skill,
                spec.local,
            )
        })
        .collect();
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    actual.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(actual.len(), count);
    assert_eq!(actual, expected);
}

#[test]
fn scree_records_are_the_plan_table() {
    assert_records(scree::specs(), SCREE_RECORDS, 42);
}

#[test]
fn cairn_records_are_the_plan_table() {
    assert_records(cairn::specs(), CAIRN_RECORDS, 15);
}

// The parsed values of hyphen-leading, `-` and repeated arguments.

fn scree_cli<S: AsRef<str>>(argv: &[S]) -> scree::Cli {
    let matches = parse(tool("scree"), argv).unwrap_or_else(|error| panic!("{error}"));
    scree::Cli::from_arg_matches(&matches).unwrap()
}

fn scree_command<S: AsRef<str>>(argv: &[S]) -> Command {
    scree_cli(argv).command.expect("a command")
}

/// What standard input holds in these tests.
const PIPED: &str = "from stdin";

fn piped() -> Input {
    Input::from_reader(Box::new(Cursor::new(format!("{PIPED}\n"))), false)
}

/// A file with `contents`, in the directory Cargo keeps for test files.
fn file(name: &str, contents: &str) -> String {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("inventory-{name}"));
    fs::write(&path, contents).unwrap();
    path.into_os_string().into_string().unwrap()
}

type Texts = Result<Vec<String>, TextError>;

/// Resolves the one text argument that a test gives to `command`.
fn text_of(command: Command, name: &str) -> Texts {
    let input = &mut piped();
    let optional = |text: Option<String>| text.into_iter().collect();
    Ok(match (command, name) {
        (Command::Add(args), "title") => vec![args.title.resolve(input)?],
        (Command::Add(args), "description") => optional(args.description.resolve(input)?),
        (Command::Add(args), "plan") => optional(args.plan.resolve(input)?),
        (Command::Add(args), "criterion") => args.criteria.resolve(input)?,
        (Command::Edit(args), "title") => optional(args.title.resolve(input)?),
        (Command::Edit(args), "description") => optional(args.description.resolve(input)?),
        (Command::Edit(args), "plan") => optional(args.plan.resolve(input)?),
        (Command::Release(args), "handoff") => optional(args.handoff.resolve(input)?),
        (Command::Check { evidence, .. }, "evidence") => optional(evidence.resolve(input)?),
        (Command::Abandon { reason, .. }, "reason") => vec![reason.resolve(input)?],
        (Command::Criteria(CriteriaCommand::Add { criterion, .. }), "criterion") => {
            vec![criterion.resolve(input)?]
        }
        (Command::Comment(CommentCommand::Add { body, .. }), "body") => vec![body.resolve(input)?],
        (Command::Comment(CommentCommand::Edit { body, .. }), "body") => vec![body.resolve(input)?],
        (Command::Decision(DecisionCommand::Add { question, .. }), "question") => {
            vec![question.resolve(input)?]
        }
        (Command::Decision(DecisionCommand::Add { options, .. }), "option") => {
            options.resolve(input)?
        }
        (Command::Decision(DecisionCommand::Answer { answer, .. }), "answer") => {
            optional(answer.resolve(input)?)
        }
        (Command::Decision(DecisionCommand::Answer { rationale, .. }), "rationale") => {
            optional(rationale.resolve(input)?)
        }
        (command, name) => panic!("no text `{name}` in {command:?}"),
    })
}

/// How a command line gives a text.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    /// A positional, or the flag of a title: no file flag.
    Title,
    Positional,
    Flag,
}

/// Every text argument of the tree: the line up to the argument, its name and
/// its form.
const TEXTS: &[(&str, &str, Form)] = &[
    ("add", "title", Form::Title),
    ("edit X --title", "title", Form::Title),
    ("add T", "description", Form::Flag),
    ("add T", "plan", Form::Flag),
    ("add T", "criterion", Form::Flag),
    ("edit X", "description", Form::Flag),
    ("edit X", "plan", Form::Flag),
    ("release X", "handoff", Form::Flag),
    ("check X#1", "evidence", Form::Flag),
    ("abandon X", "reason", Form::Positional),
    ("criteria add X", "criterion", Form::Positional),
    ("comment add X", "body", Form::Positional),
    ("comment edit X 3", "body", Form::Positional),
    ("decision add X", "question", Form::Positional),
    ("decision add X Q", "option", Form::Flag),
    ("decision answer D-1", "answer", Form::Positional),
    ("decision answer D-1 A", "rationale", Form::Flag),
];

#[test]
fn every_text_form_gives_its_value() {
    for &(base, name, form) in TEXTS {
        let given = |tail: &[&str]| {
            let mut argv: Vec<String> = base.split(' ').map(String::from).collect();
            match (form, tail) {
                // The value follows the flag. A longer tail is the file flag.
                (Form::Flag, [value]) => argv.extend([format!("--{name}"), (*value).to_owned()]),
                _ => argv.extend(tail.iter().map(|&part| part.to_owned())),
            }
            text_of(scree_command(&argv), name)
        };
        let line = format!("{base} {name}");
        for value in ["inline", "-x", "-x y", "--unknown"] {
            assert_eq!(given(&[value]).unwrap(), [value], "{line} {value}");
        }
        // A known flag is a value after a text flag. In a positional's place it
        // stays a flag.
        if form == Form::Flag || base.ends_with("--title") {
            assert_eq!(given(&["--json"]).unwrap(), ["--json"], "{line}");
        }
        assert_eq!(given(&["-"]).unwrap(), [PIPED], "{line}");
        if form == Form::Title {
            continue;
        }
        let file_flag = format!("--{name}-file");
        let path = file(&format!("{name}.txt"), "from a file\n");
        assert_eq!(
            given(&[&file_flag, &path]).unwrap(),
            ["from a file"],
            "{line}"
        );
        assert_eq!(given(&[&file_flag, "-"]).unwrap(), [PIPED], "{line}");
        let error = given(&[&file_flag, "-no-such-file"]).unwrap_err();
        assert!(
            matches!(&error, TextError::Io(source) if source.to_string().starts_with("-no-such-file: ")),
            "{line}: {error:?}"
        );
    }
}

#[test]
fn repeated_texts_keep_command_line_order() {
    let path = file("repeated.txt", "from a file\n");
    for (base, name) in [("add T", "criterion"), ("decision add X Q", "option")] {
        let flag = format!("--{name}");
        let file_flag = format!("--{name}-file");
        let mut argv: Vec<&str> = base.split(' ').collect();
        argv.extend([
            flag.as_str(),
            "-first",
            file_flag.as_str(),
            path.as_str(),
            flag.as_str(),
            "-",
            flag.as_str(),
            "last",
        ]);
        assert_eq!(
            text_of(scree_command(&argv), name).unwrap(),
            ["-first", "from a file", PIPED, "last"],
            "{base}"
        );
    }
}

#[test]
fn repeated_arguments_keep_every_value() {
    let Command::Add(args) = scree_command(&[
        "add",
        "T",
        "--blocked-by",
        "B-2",
        "--blocked-by",
        "B-1",
        "--status",
        "ready",
    ]) else {
        panic!("not add");
    };
    assert_eq!(args.blocked_by, ["B-2", "B-1"]);
    assert_eq!(args.status, NewStatus::Ready);

    let statuses = ["--status", "done", "--status", "draft", "--status", "done"];
    let expected = [Status::Done, Status::Draft, Status::Done];
    for command in ["list", "graph", "streams"] {
        let argv = [&[command][..], &statuses].concat();
        let status = match scree_command(&argv) {
            Command::List(args) => args.status,
            Command::Graph(args) => args.status,
            Command::Streams(args) => args.status,
            other => panic!("{other:?}"),
        };
        assert_eq!(status, expected, "{command}");
    }

    let Command::Done { commits, .. } =
        scree_command(&["done", "X", "--commit", "b", "--commit", "a"])
    else {
        panic!("not done");
    };
    assert_eq!(commits, ["b", "a"]);

    let Command::Link { id, shas } = scree_command(&["link", "X", "b", "a", "c"]) else {
        panic!("not link");
    };
    assert_eq!(
        (id.as_str(), shas),
        ("X", ["b", "a", "c"].map(String::from).to_vec())
    );

    let Command::Export(args) = scree_command(&["export", "B", "A", "C"]) else {
        panic!("not export");
    };
    assert_eq!(args.ids, ["B", "A", "C"]);
}

/// Hyphen-leading and `-` values outside the text arguments.
#[test]
fn other_values_with_a_hyphen_are_parsed_as_given() {
    for (comment, expected) in [("-1", -1), ("3", 3)] {
        let Command::Comment(CommentCommand::Rm { comment_id, .. }) =
            scree_command(&["comment", "rm", "X", "--", comment])
        else {
            panic!("not comment rm");
        };
        assert_eq!(comment_id, expected);
    }
    let Command::Show { id } = scree_command(&["show", "-"]) else {
        panic!("not show");
    };
    assert_eq!(id, "-");
}

#[test]
fn shared_flags_give_their_values_at_either_level() {
    let flags = [
        "--db",
        "x.db",
        "--project",
        "repo",
        "--role",
        "human",
        "--author",
        "me",
        "--session",
        "s1",
        "--json",
    ];
    let show = ["show", "X"];
    for argv in [[&flags[..], &show].concat(), [&show[..], &flags].concat()] {
        let cli = scree_cli(&argv);
        let globals = cli.global.values();
        assert_eq!(globals.db, Some(PathBuf::from("x.db")));
        assert_eq!(cli.project, Some(PathBuf::from("repo")));
        assert!(globals.json && !globals.text);
        let identity = globals.identity.unwrap();
        assert_eq!(identity.role, Some(Role::Human));
        assert_eq!(identity.author.as_deref(), Some("me"));
        assert_eq!(identity.session.as_deref(), Some("s1"));
    }
}

fn cairn_cli<S: AsRef<str>>(argv: &[S]) -> cairn::Cli {
    let matches = parse(tool("cairn"), argv).unwrap_or_else(|error| panic!("{error}"));
    cairn::Cli::from_arg_matches(&matches).unwrap()
}

/// Resolves the body of the `comment add` line that ends with `tail`.
fn cairn_body(tail: &[&str]) -> Result<String, TextError> {
    let argv = [&["comment", "add", "X"][..], tail].concat();
    match cairn_cli(&argv).command {
        cairn::Command::Comment {
            action: cairn::CommentAction::Add { body, .. },
        } => body.resolve(&mut piped()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn cairn_comment_body_forms_give_their_values() {
    for value in ["inline", "-x", "-x y", "--unknown", ""] {
        assert_eq!(cairn_body(&[value]).unwrap(), value);
    }
    for value in ["-x", "--json"] {
        assert_eq!(cairn_body(&["--", value]).unwrap(), value);
    }
    assert_eq!(cairn_body(&["-"]).unwrap(), PIPED);
    let path = file("cairn-body.txt", "from a file\n");
    assert_eq!(cairn_body(&["--body-file", &path]).unwrap(), "from a file");
    assert_eq!(cairn_body(&["--body-file", "-"]).unwrap(), PIPED);
    let error = cairn_body(&["--body-file", "-no-such-file"]).unwrap_err();
    assert!(
        matches!(&error, TextError::Io(source) if source.to_string().starts_with("-no-such-file: ")),
        "{error:?}"
    );
}

#[test]
fn cairn_comment_body_is_limited_to_64_kib() {
    for (length, fits) in [(64 * 1024, true), (64 * 1024 + 1, false)] {
        let text = "a".repeat(length);
        let path = file(&format!("cairn-body-{length}.txt"), &text);
        for tail in [&[text.as_str()][..], &["--body-file", &path]] {
            match cairn_body(tail) {
                Ok(body) => assert!(fits && body == text, "{length}"),
                Err(error) => assert!(
                    !fits && matches!(error, TextError::TooLong),
                    "{length}: {error:?}"
                ),
            }
        }
    }
}

#[test]
fn cairn_paths_give_their_source() {
    for base in [&["submit"][..], &["edit", "X"]] {
        let source = |tail: &[&str]| {
            let path = match cairn_cli(&[base, tail].concat()).command {
                cairn::Command::Submit { path, .. } | cairn::Command::Edit { path, .. } => path,
                other => panic!("{other:?}"),
            };
            path.resolve(&mut piped(), 100 * MIB).unwrap()
        };
        assert_eq!(source(&["doc.md"]), Source::Path("doc.md".into()));
        assert_eq!(source(&["--", "-x"]), Source::Path("-x".into()));
        // The bytes are unchanged, the trailing newline included.
        assert_eq!(
            source(&["-"]),
            Source::Stdin(format!("{PIPED}\n").into_bytes())
        );
    }
}

#[test]
fn cairn_repeated_and_hyphen_values_are_parsed_as_given() {
    let cairn::Command::Edit {
        id,
        base,
        addresses,
        ..
    } = cairn_cli(&[
        "edit",
        "X",
        "f",
        "--base=-1",
        "--addresses",
        "3,1",
        "--addresses",
        "2",
        "--addresses=-1",
    ])
    .command
    else {
        panic!("not edit");
    };
    assert_eq!(
        (id.as_str(), base, addresses),
        ("X", Some(-1), vec![3, 1, 2, -1])
    );

    let cairn::Command::Delete { ids, yes } = cairn_cli(&["delete", "b", "a", "b"]).command else {
        panic!("not delete");
    };
    assert_eq!(ids, ["b", "a", "b"]);
    assert!(!yes);

    for (thread, expected) in [("-1", -1), ("3", 3)] {
        for action in ["resolve", "reopen"] {
            match cairn_cli(&["comment", action, "--", thread]).command {
                cairn::Command::Comment {
                    action:
                        cairn::CommentAction::Resolve { thread_id }
                        | cairn::CommentAction::Reopen { thread_id },
                } => assert_eq!(thread_id, expected, "{action}"),
                other => panic!("{other:?}"),
            }
        }
    }

    for (given, expected) in [("3", (3, 3)), ("2-5", (2, 5))] {
        let argv = ["comment", "add", "X", "text", "--lines", given];
        let cairn::Command::Comment {
            action: cairn::CommentAction::Add { lines, .. },
        } = cairn_cli(&argv).command
        else {
            panic!("not comment add");
        };
        assert_eq!(lines, Some(expected), "{given}");
    }

    let cairn::Command::Get { target, .. } = cairn_cli(&["get", "-"]).command else {
        panic!("not get");
    };
    assert_eq!(target, "-");
}

#[test]
fn cairn_shared_flags_give_their_values_at_either_level() {
    let flags = [
        "--db",
        "x.db",
        "--project",
        "none",
        "--role",
        "reviewer",
        "--author",
        "me",
        "--session",
        "s1",
        "--json",
    ];
    let status = ["status"];
    for argv in [
        [&flags[..], &status].concat(),
        [&status[..], &flags].concat(),
    ] {
        let cli = cairn_cli(&argv);
        let globals = cli.global.values();
        assert_eq!(globals.db, Some(PathBuf::from("x.db")));
        // An ordinary value here: the tool reads it as "no detection".
        assert_eq!(cli.project.as_deref(), Some("none"));
        assert!(globals.json && !globals.text);
        let identity = globals.identity.unwrap();
        assert_eq!(identity.role, Some(Role::Human));
        assert_eq!(identity.author.as_deref(), Some("me"));
        assert_eq!(identity.session.as_deref(), Some("s1"));
    }
    // Without `--role` there is no default.
    let identity = cairn_cli(&status).global.values().identity.unwrap();
    assert_eq!(identity.role, None);
}
