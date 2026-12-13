//! A test tool's skill: the file, its check and its prose.

use std::panic::{AssertUnwindSafe, catch_unwind};

use belay_cli::{MIB, PositionalText, global_args, text_name};
use belay_core::{Categorize, Category, ErrorBody, Render, Report, Specs, Status, Style, ToolInfo};
use belay_skill::testing::assert_prose_parses;
use belay_skill::{Error, Generated, Skill, SkillCheck, SkillState};
use clap::{ArgAction, ArgGroup, Args, CommandFactory, Parser, Subcommand, ValueEnum};
use sha2::{Digest, Sha256};

global_args!("SKILLT", human = "human");

text_name!(Body, "body", "BODY", "Comment text", MIB);

const TOOL: ToolInfo = ToolInfo {
    name: "demo",
    env_prefix: "SKILLT",
    human_role: Some("human"),
    version: "1.2.3",
};

#[derive(Parser)]
#[command(name = "demo", version)]
struct Cli {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, ValueEnum)]
enum State {
    Open,
    Closed,
    #[value(hide = true)]
    Legacy,
}

#[derive(Args)]
struct ListArgs {
    /// Words to search for
    query: Option<String>,
    /// Only tickets in this state
    #[arg(long, value_enum, default_value = "open")]
    state: State,
    /// Show closed tickets too
    #[arg(long)]
    all: bool,
    /// Rows to show
    #[arg(short = 'n', env = "SKILLT_LIMIT")]
    limit: Option<u32>,
    /// A flag of the tool's own with the id `version`
    #[arg(long)]
    version: Option<String>,
    #[arg(long, hide = true)]
    secret: bool,
}

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    /// List tickets
    #[belay(reads)]
    List(ListArgs),

    /// Comment on a ticket
    #[belay(writes)]
    Comment {
        /// Ticket id
        id: String,
        #[command(flatten)]
        body: PositionalText<Body>,
    },

    #[belay(writes)]
    #[command(group(ArgGroup::new("target").required(true).args(["every", "tag"])))]
    Close {
        /// Close every ticket
        #[arg(long)]
        every: bool,
        /// Close the tickets with this tag
        #[arg(long, action = ArgAction::Append)]
        tag: Vec<String>,
    },

    /// Show tickets
    #[belay(reads)]
    Show {
        /// Ticket ids
        #[arg(required = true)]
        ids: Vec<String>,
    },

    /// Change acceptance criteria
    #[command(subcommand)]
    Criteria(Criteria),

    #[belay(writes)]
    #[command(hide = true)]
    Debug,

    #[belay(hidden_from_skill)]
    #[command(subcommand)]
    Admin(Admin),

    /// Serve the web page
    #[belay(local, hidden_from_skill)]
    Web {
        #[command(subcommand)]
        command: Option<Web>,
        #[arg(long)]
        port: Option<u16>,
    },

    /// List remotes
    #[belay(reads)]
    Remote {
        #[command(subcommand)]
        command: Option<Remote>,
    },
}

#[derive(Subcommand, belay_core::Specs)]
enum Criteria {
    /// Add a criterion
    #[belay(writes)]
    Add { text: String, notes: Vec<String> },
}

#[derive(Subcommand, belay_core::Specs)]
enum Admin {
    /// Relink the database
    #[belay(writes)]
    Relink,
}

#[derive(Subcommand, belay_core::Specs)]
enum Web {
    /// Say whether the page is served
    #[belay(reads)]
    Status,
}

#[derive(Subcommand, belay_core::Specs)]
enum Remote {
    /// Add a remote
    #[belay(writes)]
    Add,
}

const TEMPLATE: &str = "# demo\n\n{{purpose}}\n\n{{input}}\n\n{{reference}}\n";
const SLOTS: &[(&str, &str)] = &[("purpose", "Tracks tickets.\n\n    demo list\n")];
const BUILT_INS: &str = "{{input}}\n\n{{reference}}\n";

fn skill<'a>(template: &'a str, slots: &'a [(&'a str, &'a str)]) -> Skill<'a> {
    Skill {
        tool: &TOOL,
        description: "Track tickets with demo.",
        template,
        slots,
        command: Cli::command(),
        specs: Command::specs(),
        advice: &[],
    }
}

fn generated(skill: &Skill<'_>) -> String {
    skill.generate().unwrap().0
}

/// The file after its header.
fn body(file: &str) -> &str {
    file.split_once("\n---\n\n").unwrap().1
}

fn error(skill: &Skill<'_>) -> Error {
    let error = skill.generate().unwrap_err();
    assert_eq!(error.category(), Category::Failure, "{error}");
    error
}

#[test]
fn reference() {
    let file = generated(&skill(BUILT_INS, &[]));
    insta::assert_snapshot!("reference", body(&file));
}

#[test]
fn the_header_names_the_tool_and_hashes_the_body() {
    let file = generated(&skill(TEMPLATE, SLOTS));
    let (header, body) = file.split_once("\n---\n\n").unwrap();
    let hash: String = Sha256::digest(body.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        header,
        format!(
            "---\nname: demo\ndescription: Track tickets with demo.\n\
             demo_version: 1.2.3\nhash: {hash}"
        )
    );
    assert!(body.starts_with("# demo\n\nTracks tickets."), "{body}");
    assert!(body.ends_with("|\n") && !body.ends_with("\n\n"), "{body}");
}

#[test]
fn the_body_ends_in_one_newline() {
    for template in ["{{input}}{{reference}}", "{{input}}\n{{reference}}\n\n\n\n"] {
        let file = generated(&skill(template, &[]));
        assert!(file.ends_with("|\n") && !file.ends_with("\n\n"), "{file}");
    }
}

#[test]
fn input_names_the_tool() {
    let file = generated(&skill(BUILT_INS, &[]));
    assert!(
        file.contains("\n    demo <command> --<field>-file - <<'EOF'\n"),
        "{file}"
    );
}

#[test]
fn a_value_is_trimmed_at_its_end_and_not_scanned_again() {
    let slots = [
        ("a", "  see {{b}}, {{x}} and {{reference}} \n\n"),
        ("b", "B"),
    ];
    let file = generated(&skill("{{a}}|{{b}}\n{{input}}\n{{reference}}", &slots));
    assert!(
        body(&file).starts_with("  see {{b}}, {{x}} and {{reference}}|B\n"),
        "{file}"
    );
}

#[test]
fn advice_replaces_the_default_of_its_row() {
    let mut skill = skill(BUILT_INS, &[]);
    skill.advice = &[(3, "Run demo list.")];
    let file = generated(&skill);
    assert!(
        file.contains(
            "\n| 3 | `not_found` | Missing target or no running server | Run demo list. |\n"
        ),
        "{file}"
    );
    assert!(!file.contains("Check the id"), "{file}");
    assert!(file.contains("Fix the command. Run it with --help."));
}

#[test]
fn a_text_positional_is_written_after_the_id() {
    let file = generated(&skill(BUILT_INS, &[]));
    assert!(
        file.contains("### `demo comment <ID> <BODY|--body-file <PATH>>`\n"),
        "{file}"
    );
}

#[test]
fn an_optional_group_has_square_brackets() {
    let mut skill = skill(BUILT_INS, &[]);
    skill.command = clap::Command::new("demo").subcommand(
        clap::Command::new("list")
            .arg(clap::Arg::new("query"))
            .arg(clap::Arg::new("file").short('f'))
            .group(ArgGroup::new("source").args(["query", "file"])),
    );
    let file = generated(&skill);
    // No flag is global, so there is no list of global flags either.
    assert!(
        body(&file).contains("### `demo list [QUERY|-f <FILE>]`\n\n- `<QUERY>`\n- `-f <FILE>`\n"),
        "{file}"
    );
    assert!(!file.contains("Global flags"), "{file}");
}

#[test]
fn an_unknown_slot_is_an_error() {
    for (template, name) in [
        ("{{input}}{{reference}}{{other}}", "other"),
        // A name is not trimmed.
        ("{{input}}{{ reference }}", " reference "),
    ] {
        let error = error(&skill(template, &[]));
        assert!(
            matches!(&error, Error::UnknownSlot(slot) if slot == name),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!("the skill template names an unknown slot {name}")
        );
    }
}

#[test]
fn an_unused_slot_is_an_error() {
    let slots = [("extra", "text")];
    for (template, slots, name) in [
        ("{{input}}{{reference}}", &slots[..], "extra"),
        ("{{input}}", &[], "reference"),
        ("{{reference}}", &[], "input"),
    ] {
        let error = error(&skill(template, slots));
        assert!(
            matches!(&error, Error::UnusedSlot(slot) if slot == name),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!("the skill template does not use the slot {name}")
        );
    }
}

#[test]
fn an_unterminated_slot_is_an_error() {
    let error = error(&skill("{{input}}{{reference}", &[]));
    assert!(matches!(error, Error::UnterminatedSlot), "{error:?}");
    assert_eq!(
        error.to_string(),
        "the skill template has an unterminated slot"
    );
}

#[test]
fn a_built_in_slot_name_is_reserved() {
    for name in ["reference", "input"] {
        let slots = [(name, "text")];
        let error = error(&skill(BUILT_INS, &slots));
        assert!(
            matches!(&error, Error::ReservedSlot(slot) if slot == name),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!("the slot name {name} is built in")
        );
    }
}

#[test]
fn a_description_of_two_lines_is_an_error() {
    for description in ["one\ntwo", "one\rtwo", "one\n"] {
        let mut skill = skill(BUILT_INS, &[]);
        skill.description = description;
        let error = error(&skill);
        assert!(matches!(error, Error::Description), "{error:?}");
        assert_eq!(error.to_string(), "the skill description must be one line");
    }
}

#[test]
fn advice_for_a_code_without_a_row_is_an_error() {
    for code in [9, 10] {
        let advice = [(code, "text")];
        let mut skill = skill(BUILT_INS, &[]);
        skill.advice = &advice;
        let error = error(&skill);
        assert!(
            matches!(error, Error::UnknownExit(c) if c == code),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!("advice names exit code {code}, which has no row")
        );
    }
}

#[test]
fn a_command_without_a_record_is_an_error() {
    // `admin relink` has a record that hides it, and needs it all the same.
    for path in ["list", "criteria add", "admin relink", "web status"] {
        let mut skill = skill(BUILT_INS, &[]);
        skill.specs.retain(|spec| spec.path.join(" ") != path);
        let error = error(&skill);
        assert!(
            matches!(&error, Error::MissingRecord(p) if p == path),
            "{error:?}"
        );
        assert_eq!(
            error.to_string(),
            format!("the command {path} has no record")
        );
    }
}

#[test]
fn a_command_that_clap_hides_needs_no_record() {
    let mut skill = skill(BUILT_INS, &[]);
    skill.specs.retain(|spec| spec.path != ["debug"]);
    skill.generate().unwrap();
}

#[test]
fn check_compares_the_bytes() {
    let skill = skill(TEMPLATE, SLOTS);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("SKILL.md");
    let shown = path.to_str().unwrap();
    let file = generated(&skill);
    let expect = |state: SkillState, name: &str, status: Status| {
        let check = skill.check(&path).unwrap();
        assert_eq!(
            check,
            SkillCheck {
                path: shown.to_owned(),
                state
            }
        );
        assert_eq!(check.status(), status);
        assert!(check.warnings().is_empty());
        assert_eq!(
            check.json().unwrap(),
            format!(r#"{{"path":"{shown}","state":"{name}"}}"#)
        );
        assert_eq!(
            check.text(&Style { color: true }),
            format!("{name}: {shown}")
        );
        assert_eq!(check.raw(), None);
    };

    expect(SkillState::Missing, "missing", Status::Findings);
    std::fs::write(&path, &file).unwrap();
    expect(SkillState::Current, "current", Status::Done);
    std::fs::write(&path, format!("{file}x")).unwrap();
    expect(SkillState::Different, "different", Status::Findings);
}

#[test]
fn check_cannot_read_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    let error = skill(BUILT_INS, &[]).check(dir.path()).unwrap_err();
    assert!(
        matches!(&error, Error::Read { path, .. } if path == dir.path()),
        "{error:?}"
    );
    assert_eq!(error.category(), Category::Storage);
    let own = format!("cannot read {}", dir.path().display());
    assert_eq!(error.to_string(), own);
    // The source is added once, by the body.
    let source = std::error::Error::source(&error).unwrap().to_string();
    assert_eq!(ErrorBody::new(&error).message, format!("{own}: {source}"));
}

#[test]
fn check_reports_a_skill_that_cannot_be_generated_first() {
    let dir = tempfile::tempdir().unwrap();
    let error = skill("{{input}}", &[]).check(dir.path()).unwrap_err();
    assert!(matches!(error, Error::UnusedSlot(_)), "{error:?}");
}

#[test]
fn a_generated_file_is_written_unchanged() {
    let file = Generated("a \"file\"\n".to_owned());
    assert_eq!(file.status(), Status::Done);
    assert_eq!(file.raw(), Some(file.0.as_bytes()));
    assert_eq!(file.text(&Style { color: true }), file.0);
    assert_eq!(file.json().unwrap(), r#""a \"file\"\n""#);
}

/// What `assert_prose_parses` panics with, or `None` if it passes.
fn prose_panic(template: &str, slots: &[(&str, &str)]) -> Option<String> {
    let skill = skill(template, slots);
    let panic = catch_unwind(AssertUnwindSafe(|| assert_prose_parses(&skill))).err()?;
    Some(*panic.downcast::<String>().expect("a formatted message"))
}

#[track_caller]
fn parses(template: &str) {
    assert_eq!(prose_panic(template, &[]), None, "{template}");
}

/// Asserts that the prose fails on the command `line`.
#[track_caller]
fn rejects(template: &str, line: &str) {
    let message = prose_panic(template, &[]).expect(template);
    assert!(message.contains(&format!("`{line}`")), "{message}");
}

#[track_caller]
fn finds_nothing(template: &str) {
    let message = prose_panic(template, &[]).expect(template);
    assert_eq!(message, "the skill prose shows no `demo` command");
}

#[test]
fn prose_reads_fenced_blocks() {
    for fence in ["```", "~~~", "  ```sh"] {
        parses(&format!("{fence}\ndemo list --all\n{fence}\n"));
        rejects(&format!("{fence}\ndemo nope\n{fence}\n"), "demo nope");
    }
}

#[test]
fn prose_reads_indented_blocks() {
    parses("Run:\n\n    demo show 1 2\n");
    rejects("Run:\n\n    demo show\n", "demo show");
}

#[test]
fn prose_reads_the_tool_slots_but_not_the_built_in_ones() {
    // `{{input}}` shows `demo <command>`, which would not parse.
    assert_eq!(prose_panic(BUILT_INS, SLOTS), None);
    let slots = [("purpose", "    demo nope\n")];
    let message = prose_panic("    demo list\n", &slots).unwrap();
    assert!(message.contains("`demo nope`"), "{message}");
}

#[test]
fn a_block_ends_with_its_text() {
    let slots = [("a", "```\ndemo list\n"), ("b", "demo nope\n")];
    assert_eq!(prose_panic("demo nope", &slots), None);
}

#[test]
fn prose_ignores_other_lines() {
    parses("demo nope\n  demo nope\n\n    demo list\n    demonstrate\n    # demo nope\n");
}

#[test]
fn prose_skips_a_heredoc_up_to_its_delimiter() {
    for (opener, end) in [
        ("<<'EOF'", "EOF"),
        ("<< EOF", "EOF"),
        ("<<-END", "\tEND"),
        ("<<- \"END\"", "END"),
    ] {
        let block = format!("```\ndemo comment 1 --body-file - {opener}\ndemo nope\n```\n{end}\n");
        parses(&format!("{block}```\n"));
        rejects(&format!("{block}demo nah\n```\n"), "demo nah");
    }
}

#[test]
fn a_here_string_opens_no_heredoc() {
    rejects(
        "    demo list <<<x\n    demo list <<< x\n    demo nope\n",
        "demo nope",
    );
}

#[test]
fn prose_joins_continued_lines() {
    // The first line alone lacks the required group.
    parses("```\ndemo close \\\n  --tag \\\n  old\n```\n");
    rejects("    demo list \\\n      --nope\n", "demo list       --nope");
    // A continuation does not take the end of its block.
    rejects("```\ndemo list \\\n```\n\n    demo nope\n", "demo nope");
}

#[test]
fn prose_commands_end_where_the_shell_takes_over() {
    for end in ["|", ">", ">>", "&&", ";"] {
        parses(&format!("    demo list {end} nope --nope\n"));
    }
}

#[test]
fn help_and_version_count_as_commands() {
    parses("    demo --help\n");
    parses("    demo --version\n");
    parses("    demo list --help\n");
}

#[test]
fn a_command_with_an_unbalanced_quote_panics() {
    rejects("    demo comment 1 \"open\n", "demo comment 1 \"open");
}

#[test]
fn prose_without_a_command_panics() {
    finds_nothing("");
    finds_nothing("demo list\n\n```\nother list\n```\n");
}
