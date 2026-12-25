use std::fs;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};

use belay_cli::{
    ByteSource, Input, MIB, OptionalPositionalText, PositionalText, RepeatedText, Source, TextArg,
    TextCause, TextError, TextName, TitleFlag, TitlePositional, source_help, text_name,
    usage_in_typed_order,
};
use belay_core::{Categorize, Category, ErrorBody};
use clap::{Args, Command, CommandFactory, Parser, error::ErrorKind};

text_name!(
    Description,
    "description",
    "DESCRIPTION",
    "Description text",
    MIB
);
text_name!(Body, "body", "BODY", "Body text", MIB);
text_name!(Answer, "answer", "TEXT", "Answer text", MIB);
text_name!(Criterion, "criterion", "CRITERION", "Criterion text", MIB);
text_name!(Title, "title", "TITLE", "Title text", MIB);

// A `ByteSource` whose argument names something the default sentence does not.
source_help!(ImportPath, "JSON file to import, or `-` for stdin");
/// A tiny limit, to test the boundary.
const LIMIT: u64 = 4;
text_name!(Short, "short", "SHORT", "Short text", LIMIT);

/// One command for each type, with the tiny-limit name `S` where limits are
/// under test.
#[derive(Debug, Parser)]
#[command(name = "tool")]
enum Cli {
    Arg {
        #[command(flatten)]
        description: TextArg<Description>,
        #[command(flatten)]
        short: TextArg<Short>,
        #[arg(long)]
        json: bool,
    },
    Positional {
        id: String,
        #[command(flatten)]
        body: PositionalText<Body>,
        #[arg(long)]
        json: bool,
    },
    Answer {
        id: String,
        #[command(flatten)]
        answer: OptionalPositionalText<Answer>,
        #[arg(long, conflicts_with = "answer")]
        accept: bool,
        #[arg(long, conflicts_with = "answer")]
        option: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    Repeated {
        #[command(flatten)]
        criterion: RepeatedText<Criterion>,
        #[arg(long)]
        json: bool,
    },
    Add {
        #[command(flatten)]
        title: TitlePositional<Title>,
        #[arg(long)]
        json: bool,
    },
    Edit {
        #[command(flatten)]
        title: TitleFlag<Title>,
    },
    Submit {
        #[command(flatten)]
        source: ByteSource,
        #[arg(long)]
        json: bool,
    },
    ShortPositional {
        #[command(flatten)]
        text: PositionalText<Short>,
    },
    ShortOptional {
        #[command(flatten)]
        text: OptionalPositionalText<Short>,
    },
    ShortRepeated {
        #[command(flatten)]
        text: RepeatedText<Short>,
    },
    ShortTitle {
        #[command(flatten)]
        text: TitlePositional<Short>,
    },
    ShortTitleFlag {
        #[command(flatten)]
        text: TitleFlag<Short>,
    },
}

fn parse(args: &[&str]) -> Cli {
    Cli::try_parse_from([&["tool"], args].concat()).unwrap_or_else(|e| panic!("{args:?}: {e}"))
}

fn rejects(args: &[&str]) -> ErrorKind {
    Cli::try_parse_from([&["tool"], args].concat())
        .expect_err(&format!("{args:?} parsed"))
        .kind()
}

/// Parses and resolves, with every result as a list of texts. Each binding
/// states the signature of one `resolve`.
fn resolve(args: &[&str], input: &mut Input) -> Result<Vec<String>, TextError> {
    let optional = |text: Option<String>| text.into_iter().collect();
    Ok(match parse(args) {
        Cli::Arg {
            description, short, ..
        } => {
            let description: Result<Option<String>, TextError> = description.resolve(input);
            let mut texts: Vec<String> = optional(description?);
            texts.extend(short.resolve(input)?);
            texts
        }
        Cli::Positional { body, .. } => {
            let body: Result<String, TextError> = body.resolve(input);
            vec![body?]
        }
        Cli::Answer { answer, .. } => {
            let answer: Result<Option<String>, TextError> = answer.resolve(input);
            optional(answer?)
        }
        Cli::Repeated { criterion, .. } => {
            let criterion: Result<Vec<String>, TextError> = criterion.resolve(input);
            criterion?
        }
        Cli::Add { title, .. } => {
            let title: Result<String, TextError> = title.resolve(input);
            vec![title?]
        }
        Cli::Edit { title } => {
            let title: Result<Option<String>, TextError> = title.resolve(input);
            optional(title?)
        }
        Cli::Submit { .. } => panic!("a ByteSource has no text"),
        Cli::ShortPositional { text } => vec![text.resolve(input)?],
        Cli::ShortOptional { text } => optional(text.resolve(input)?),
        Cli::ShortRepeated { text } => text.resolve(input)?,
        Cli::ShortTitle { text } => vec![text.resolve(input)?],
        Cli::ShortTitleFlag { text } => optional(text.resolve(input)?),
    })
}

fn bytes_of(args: &[&str], input: &mut Input, limit: u64) -> Result<Source, TextError> {
    let Cli::Submit { source, .. } = parse(args) else {
        panic!("{args:?} is not a submit");
    };
    let source: Result<Source, TextError> = source.resolve(input, limit);
    source
}

/// The `PATH` argument of a submit, as parsed and unresolved.
fn source_of(args: &[&str]) -> ByteSource {
    let Cli::Submit { source, .. } = parse(args) else {
        panic!("{args:?} is not a submit");
    };
    source
}

fn piped(bytes: &[u8]) -> Input {
    Input::from_reader(Box::new(Cursor::new(bytes.to_vec())), false)
}

fn terminal() -> Input {
    Input::from_reader(Box::new(Cursor::new(b"typed".to_vec())), true)
}

/// Writes a file whose name is unique to the calling test and `name`.
fn file(name: &str, bytes: &[u8]) -> String {
    let test = std::thread::current()
        .name()
        .expect("tests run on named threads")
        .replace("::", "-");
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("text-{}-{test}-{name}", std::process::id()));
    fs::write(&path, bytes).unwrap();
    path.into_os_string().into_string().unwrap()
}

/// Every command that can take inline text, as the arguments before it.
const INLINE: &[&[&str]] = &[
    &["arg", "--description"],
    &["positional", "BEL-1"],
    &["answer", "BEL-1"],
    &["repeated", "--criterion"],
    &["add"],
    &["edit", "--title"],
];

/// Every command with a file flag, as the arguments before the path.
const FILE: &[&[&str]] = &[
    &["arg", "--description-file"],
    &["positional", "BEL-1", "--body-file"],
    &["answer", "BEL-1", "--answer-file"],
    &["repeated", "--criterion-file"],
];

/// The tiny-limit commands that take inline text.
const SHORT_INLINE: &[&[&str]] = &[
    &["arg", "--short"],
    &["short-positional"],
    &["short-optional"],
    &["short-repeated", "--short"],
    &["short-title"],
    &["short-title-flag", "--short"],
];

/// The tiny-limit commands with a file flag.
const SHORT_FILE: &[&[&str]] = &[
    &["arg", "--short-file"],
    &["short-positional", "--short-file"],
    &["short-optional", "--short-file"],
    &["short-repeated", "--short-file"],
];

fn with<'a>(prefix: &[&'a str], value: &'a str) -> Vec<&'a str> {
    [prefix, &[value]].concat()
}

/// Resolves `bytes` from every source that applies the standard input and file
/// rules, and hands each result to `check`.
fn from_stdin_and_file(
    inline: &[&[&str]],
    files: &[&[&str]],
    bytes: &[u8],
    check: impl Fn(Result<Vec<String>, TextError>, &[&str]),
) {
    let path = file("input", bytes);
    for prefix in inline {
        let args = with(prefix, "-");
        check(resolve(&args, &mut piped(bytes)), &args);
    }
    for prefix in files {
        let args = with(prefix, "-");
        check(resolve(&args, &mut piped(bytes)), &args);
        let args = with(prefix, &path);
        check(resolve(&args, &mut piped(b"unused")), &args);
    }
}

const AWKWARD: &str = "`tick` $(rm -rf /) 'single' \"double\"\n````md\n```sh\n$HOME\n```\n````";

#[test]
fn awkward_text_arrives_unchanged_from_every_source() {
    for prefix in INLINE {
        let args = with(prefix, AWKWARD);
        assert_eq!(
            resolve(&args, &mut piped(b"")).unwrap(),
            [AWKWARD],
            "{args:?}"
        );
    }
    from_stdin_and_file(INLINE, FILE, AWKWARD.as_bytes(), |result, args| {
        assert_eq!(result.unwrap(), [AWKWARD], "{args:?}");
    });
}

#[test]
fn exactly_one_trailing_newline_is_stripped_from_stdin_and_files() {
    for (bytes, text) in [
        ("a\n", "a"),
        ("a\r\n", "a"),
        ("a\n\n", "a\n"),
        ("a\r\n\r\n", "a\r\n"),
        ("a\n\r\n", "a\n"),
        ("a\r", "a\r"),
        (" a \n", " a "),
        ("\na", "\na"),
    ] {
        from_stdin_and_file(INLINE, FILE, bytes.as_bytes(), |result, args| {
            assert_eq!(result.unwrap(), [text], "{bytes:?} {args:?}");
        });
    }
}

#[test]
fn inline_text_keeps_its_newline() {
    for prefix in INLINE {
        let args = with(prefix, "a\r\n");
        assert_eq!(
            resolve(&args, &mut piped(b"")).unwrap(),
            ["a\r\n"],
            "{args:?}"
        );
    }
}

#[test]
fn invalid_utf8_from_stdin_or_a_file_is_invalid() {
    from_stdin_and_file(INLINE, FILE, b"a\xff", |result, args| {
        let error = result.unwrap_err();
        assert!(
            matches!(error.cause, TextCause::NotUtf8),
            "{args:?}: {error:?}"
        );
        assert_eq!(error.category(), Category::Invalid);
    });
}

#[cfg(unix)]
#[test]
fn inline_invalid_utf8_is_a_clap_error() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let error = Cli::try_parse_from([
        OsStr::new("tool"),
        OsStr::new("add"),
        OsStr::from_bytes(b"a\xff"),
    ])
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidUtf8);
}

#[test]
fn text_at_the_limit_passes_from_every_source() {
    // The last case has four bytes in two characters.
    for text in ["abcd", "éé"] {
        for prefix in SHORT_INLINE {
            let args = with(prefix, text);
            assert_eq!(resolve(&args, &mut piped(b"")).unwrap(), [text], "{args:?}");
        }
        for ending in ["", "\n", "\r\n"] {
            let bytes = format!("{text}{ending}");
            from_stdin_and_file(
                SHORT_INLINE,
                SHORT_FILE,
                bytes.as_bytes(),
                |result, args| {
                    assert_eq!(result.unwrap(), [text], "{bytes:?} {args:?}");
                },
            );
        }
    }
}

#[test]
fn text_over_the_limit_is_invalid_from_every_source() {
    let too_long = |result: Result<Vec<String>, TextError>, args: &[&str]| {
        let error = result.unwrap_err();
        assert!(
            matches!(error.cause, TextCause::TooLong),
            "{args:?}: {error:?}"
        );
        assert_eq!(error.category(), Category::Invalid);
    };
    // Five bytes in three characters: the limit counts bytes. An inline
    // newline counts, since only stdin and files strip it.
    for text in ["abcde", "ééa", "abcd\n"] {
        for prefix in SHORT_INLINE {
            let args = with(prefix, text);
            too_long(resolve(&args, &mut piped(b"")), &args);
        }
    }
    // The longer cases are cut by the bounded read, the last two inside a
    // character and just after a newline.
    for bytes in [
        "abcde",
        "abcde\n",
        "abcde\r\n",
        "abcd\n\n",
        "abcd\r\n\r\n",
        "abcdefghij",
        "abcdefé",
        "abcde\r\nmore",
    ] {
        from_stdin_and_file(
            SHORT_INLINE,
            SHORT_FILE,
            bytes.as_bytes(),
            |result, args| too_long(result, args),
        );
    }
}

#[test]
fn an_endless_source_stops_at_the_limit() {
    let mut input = Input::from_reader(Box::new(io::repeat(b'a')), false);
    let error = resolve(&["short-title", "-"], &mut input).unwrap_err();
    assert!(matches!(error.cause, TextCause::TooLong), "{error:?}");

    let mut input = Input::from_reader(Box::new(io::repeat(b'a')), false);
    let error = bytes_of(&["submit", "-"], &mut input, LIMIT).unwrap_err();
    assert!(matches!(error.cause, TextCause::TooLong), "{error:?}");
}

#[test]
fn the_real_limit_of_a_name_applies() {
    assert_eq!(Description::LIMIT, 1024 * 1024);
    let mut bytes = vec![b'a'; MIB as usize];
    let args = ["arg", "--description", "-"];
    assert_eq!(
        resolve(&args, &mut piped(&bytes)).unwrap()[0].len(),
        bytes.len()
    );
    bytes.push(b'a');
    let error = resolve(&args, &mut piped(&bytes)).unwrap_err();
    assert!(matches!(error.cause, TextCause::TooLong), "{error:?}");
}

#[test]
fn empty_stdin_or_file_is_a_usage_error() {
    // A lone newline is empty once stripped.
    for bytes in ["", "\n", "\r\n"] {
        from_stdin_and_file(INLINE, FILE, bytes.as_bytes(), |result, args| {
            let error = result.unwrap_err();
            assert!(
                matches!(error.cause, TextCause::Empty),
                "{bytes:?} {args:?}: {error:?}"
            );
            assert_eq!(error.category(), Category::Usage);
        });
    }
}

#[test]
fn empty_inline_text_reaches_the_caller() {
    for prefix in INLINE {
        let args = with(prefix, "");
        assert_eq!(resolve(&args, &mut piped(b"")).unwrap(), [""], "{args:?}");
    }
}

#[test]
fn absent_optional_text_resolves_to_nothing_without_reading() {
    for args in [&["arg"][..], &["answer", "BEL-1"], &["repeated"], &["edit"]] {
        assert!(
            resolve(args, &mut terminal()).unwrap().is_empty(),
            "{args:?}"
        );
    }
}

#[test]
fn terminal_input_is_refused() {
    let dash = INLINE.iter().chain(FILE).map(|prefix| with(prefix, "-"));
    for args in dash {
        let error = resolve(&args, &mut terminal()).unwrap_err();
        assert!(
            matches!(error.cause, TextCause::Terminal),
            "{args:?}: {error:?}"
        );
        assert_eq!(error.category(), Category::Usage);
    }
    let error = bytes_of(&["submit", "-"], &mut terminal(), LIMIT).unwrap_err();
    assert!(matches!(error.cause, TextCause::Terminal), "{error:?}");
}

#[test]
fn other_sources_work_on_a_terminal() {
    let path = file("input", b"from file");
    assert_eq!(
        resolve(&["add", "inline"], &mut terminal()).unwrap(),
        ["inline"]
    );
    assert_eq!(
        resolve(&["arg", "--description-file", &path], &mut terminal()).unwrap(),
        ["from file"]
    );
}

fn assert_second_stdin<T: std::fmt::Debug>(result: Result<T, TextError>) {
    let error = result.unwrap_err();
    assert!(matches!(error.cause, TextCause::SecondStdin), "{error:?}");
    assert_eq!(error.category(), Category::Usage);
}

#[test]
fn a_second_dash_is_refused() {
    for args in [
        // Two arguments, in each pairing of inline `-` and `--name-file -`.
        &["arg", "--description", "-", "--short", "-"][..],
        &["arg", "--description", "-", "--short-file", "-"],
        &["arg", "--description-file", "-", "--short", "-"],
        &["arg", "--description-file", "-", "--short-file", "-"],
        // One repeated argument.
        &["repeated", "--criterion", "-", "--criterion", "-"],
        &["repeated", "--criterion", "-", "--criterion-file", "-"],
        &["repeated", "--criterion-file", "-", "--criterion-file", "-"],
    ] {
        assert_second_stdin(resolve(args, &mut piped(b"a")));
    }
}

#[test]
fn stdin_is_shared_between_text_and_byte_sources() {
    let mut input = piped(b"a");
    resolve(&["add", "-"], &mut input).unwrap();
    assert_second_stdin(bytes_of(&["submit", "-"], &mut input, LIMIT));

    let mut input = piped(b"a");
    bytes_of(&["submit", "-"], &mut input, LIMIT).unwrap();
    assert_second_stdin(resolve(&["add", "-"], &mut input));
    assert_second_stdin(bytes_of(&["submit", "-"], &mut input, LIMIT));
}

#[test]
fn a_failed_read_still_uses_up_stdin() {
    let mut input = piped(b"");
    resolve(&["add", "-"], &mut input).unwrap_err();
    assert_second_stdin(resolve(&["add", "-"], &mut input));
}

#[test]
fn repeated_values_keep_command_line_order_across_both_flags() {
    let first = file("first", b"two\n");
    let second = file("second", b"four");
    let args = [
        "repeated",
        "--criterion",
        "one",
        "--criterion-file",
        &first,
        "--json",
        "--criterion=-",
        &format!("--criterion-file={second}"),
        "--criterion",
        "five",
    ];
    assert_eq!(
        resolve(&args, &mut piped(b"three\n")).unwrap(),
        ["one", "two", "three", "four", "five"]
    );

    let args = [
        "repeated",
        "--criterion-file",
        &second,
        "--criterion",
        "one",
        "--criterion-file",
        &first,
    ];
    assert_eq!(
        resolve(&args, &mut piped(b"")).unwrap(),
        ["four", "one", "two"]
    );
}

#[test]
fn the_limit_applies_to_each_repeated_value() {
    let args = ["short-repeated", "--short", "abcd", "--short", "efgh"];
    assert_eq!(resolve(&args, &mut piped(b"")).unwrap(), ["abcd", "efgh"]);
}

/// The reader behind a failing standard input.
struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("pipe broke"))
    }
}

#[test]
fn a_failed_stdin_read_is_an_io_error() {
    let mut input = Input::from_reader(Box::new(Broken), false);
    let error = resolve(&["add", "-"], &mut input).unwrap_err();
    assert!(matches!(error.cause, TextCause::Io(_)), "{error:?}");
    assert_eq!(error.category(), Category::Usage);
    assert_eq!(
        ErrorBody::new(&error).message,
        "title: cannot read the input: pipe broke"
    );
}

#[test]
fn an_unreadable_file_is_an_io_error_that_names_the_path() {
    let missing = format!("{}/no-such-file", env!("CARGO_TARGET_TMPDIR"));
    // A directory opens but cannot be read.
    let directory = env!("CARGO_TARGET_TMPDIR");
    for path in [missing.as_str(), directory] {
        for prefix in FILE {
            let args = with(prefix, path);
            let error = resolve(&args, &mut piped(b"")).unwrap_err();
            assert!(
                matches!(error.cause, TextCause::Io(_)),
                "{args:?}: {error:?}"
            );
            assert_eq!(error.category(), Category::Usage);
            let message = ErrorBody::new(&error).message;
            assert!(
                message.contains(&format!("cannot read the input: {path}: ")),
                "{message}"
            );
        }
    }
    let error = resolve(&["arg", "--description-file", &missing], &mut piped(b"")).unwrap_err();
    let TextCause::Io(source) = error.cause else {
        panic!("{error:?}");
    };
    assert_eq!(source.kind(), io::ErrorKind::NotFound);
}

#[test]
fn an_error_names_its_argument() {
    let error = resolve(&["arg", "--short", "toolong"], &mut piped(b"")).unwrap_err();
    assert_eq!(error.field, "short");
    assert_eq!(
        ErrorBody::new(&error).message,
        "short: the input is over the size limit"
    );
    let error = resolve(&["repeated", "--criterion", "-"], &mut terminal()).unwrap_err();
    assert_eq!(error.field, "criterion");
    let error = bytes_of(&["submit", "-"], &mut terminal(), LIMIT).unwrap_err();
    assert_eq!(error.field, "path");
}

#[test]
fn byte_source_returns_stdin_unchanged() {
    for bytes in [&b"\xff\x00\xfe"[..], b"a\n", b"a\r\n", b"\n", b"", b"abcd"] {
        assert_eq!(
            bytes_of(&["submit", "-"], &mut piped(bytes), LIMIT).unwrap(),
            Source::Stdin(bytes.to_vec())
        );
    }
}

#[test]
fn byte_source_over_the_limit_is_invalid() {
    // A trailing newline counts: nothing is stripped.
    for bytes in [&b"abcde"[..], b"abcd\n", b"abcdefghij"] {
        let error = bytes_of(&["submit", "-"], &mut piped(bytes), LIMIT).unwrap_err();
        assert!(matches!(error.cause, TextCause::TooLong), "{error:?}");
        assert_eq!(error.category(), Category::Invalid);
    }
}

#[test]
fn asking_a_byte_source_costs_nothing() {
    // A tool that must refuse `-` before it drains a producer's pipe can ask
    // which source the caller named, without resolving.
    let dash = source_of(&["submit", "-"]);
    assert!(dash.is_stdin());
    assert_eq!(dash.path(), Path::new("-"));

    let named = source_of(&["submit", "no/such/file"]);
    assert!(!named.is_stdin());
    assert_eq!(named.path(), Path::new("no/such/file"));

    // Only the bare `-` means standard input, as in `resolve`.
    let near = source_of(&["submit", "./-"]);
    assert!(!near.is_stdin());
    assert_eq!(near.path(), Path::new("./-"));

    // Nothing was read: the same `Input` still holds its bytes.
    let mut input = piped(b"abc");
    assert!(source_of(&["submit", "-"]).is_stdin());
    assert_eq!(
        bytes_of(&["submit", "-"], &mut input, LIMIT).unwrap(),
        Source::Stdin(b"abc".to_vec())
    );
}

#[test]
fn byte_source_path_is_returned_without_touching_it() {
    for path in ["no/such/file", ".", "./-"] {
        let mut input = terminal();
        assert_eq!(
            bytes_of(&["submit", path], &mut input, 0).unwrap(),
            Source::Path(PathBuf::from(path))
        );
        // Standard input is still unused.
        assert!(matches!(
            bytes_of(&["submit", "-"], &mut input, 0),
            Err(TextError {
                cause: TextCause::Terminal,
                ..
            })
        ));
    }
}

fn subcommand(name: &str) -> Command {
    let mut cli = Cli::command();
    cli.build();
    cli.find_subcommand(name).unwrap().clone()
}

/// The ids, long flags and value names of the arguments in `group`.
fn group_members(command: &Command, group: &str) -> Vec<(String, Option<String>, String)> {
    let group = command
        .get_groups()
        .find(|g| g.get_id() == group)
        .unwrap_or_else(|| panic!("no group {group}"));
    group
        .get_args()
        .map(|id| {
            let arg = command.get_arguments().find(|a| a.get_id() == id).unwrap();
            (
                id.to_string(),
                arg.get_long().map(str::to_owned),
                arg.get_value_names().unwrap().join(" "),
            )
        })
        .collect()
}

fn member(id: &str, long: Option<&str>, value: &str) -> (String, Option<String>, String) {
    (id.to_owned(), long.map(str::to_owned), value.to_owned())
}

#[test]
fn the_command_passes_clap_debug_assert() {
    Cli::command().debug_assert();
}

#[test]
fn ids_flags_value_names_and_groups_are_as_declared() {
    let cases = [
        (
            "arg",
            "description",
            vec![
                member("description_inline", Some("description"), "DESCRIPTION"),
                member("description_file", Some("description-file"), "PATH"),
            ],
            false,
            false,
        ),
        (
            "positional",
            "body",
            vec![
                member("body_inline", None, "BODY"),
                member("body_file", Some("body-file"), "PATH"),
            ],
            true,
            false,
        ),
        (
            "answer",
            "answer",
            vec![
                member("answer_inline", None, "TEXT"),
                member("answer_file", Some("answer-file"), "PATH"),
            ],
            false,
            false,
        ),
        (
            "repeated",
            "criterion",
            vec![
                member("criterion_inline", Some("criterion"), "CRITERION"),
                member("criterion_file", Some("criterion-file"), "PATH"),
            ],
            false,
            true,
        ),
        (
            "add",
            "title",
            vec![member("title_inline", None, "TITLE")],
            true,
            false,
        ),
        (
            "edit",
            "title",
            vec![member("title_inline", Some("title"), "TITLE")],
            false,
            false,
        ),
    ];
    for (name, group_id, members, required, multiple) in cases {
        let command = subcommand(name);
        assert_eq!(group_members(&command, group_id), members, "{name}");
        let mut group = command
            .get_groups()
            .find(|g| g.get_id() == group_id)
            .unwrap()
            .clone();
        assert_eq!(group.is_required_set(), required, "{name}");
        assert_eq!(group.is_multiple(), multiple, "{name}");
        // A file flag can stand in for a positional, so only the group is
        // required. A positional title has no other member, so it is too.
        for (id, ..) in members {
            let arg = command
                .get_arguments()
                .find(|a| a.get_id() == id.as_str())
                .unwrap();
            assert_eq!(arg.is_required_set(), name == "add", "{name} {id}");
            assert!(arg.is_allow_hyphen_values_set(), "{name} {id}");
        }
    }
}

#[test]
fn a_title_positional_is_not_required_in_an_update() {
    let update = TitlePositional::<Title>::augment_args_for_update(Command::new("tool"));
    let title = update
        .get_arguments()
        .find(|a| a.get_id() == "title_inline")
        .unwrap();
    assert!(!title.is_required_set());
}

#[test]
fn each_type_reports_its_group_id() {
    assert_eq!(TextArg::<Body>::group_id().unwrap(), "body");
    assert_eq!(PositionalText::<Body>::group_id().unwrap(), "body");
    assert_eq!(OptionalPositionalText::<Body>::group_id().unwrap(), "body");
    assert_eq!(RepeatedText::<Body>::group_id().unwrap(), "body");
    assert_eq!(TitlePositional::<Body>::group_id().unwrap(), "body");
    assert_eq!(TitleFlag::<Body>::group_id().unwrap(), "body");
    assert_eq!(ByteSource::<()>::group_id().unwrap(), "byte_source");
}

/// `clap` panics while it builds a command that flattens an `Option` of a type
/// without a group.
#[test]
fn an_optional_byte_source_builds_and_still_requires_its_path() {
    #[derive(Debug, Parser)]
    #[command(name = "tool")]
    struct Optional {
        #[command(flatten)]
        source: Option<ByteSource>,
    }

    let parsed = Optional::try_parse_from(["tool", "f"]).unwrap();
    assert_eq!(parsed.source.unwrap().path(), Path::new("f"));
    let error = Optional::try_parse_from(["tool"]).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
}

#[test]
fn help_comes_from_the_name() {
    let command = subcommand("arg");
    let help = |id: &str| {
        command
            .get_arguments()
            .find(|a| a.get_id() == id)
            .and_then(|a| a.get_help())
            .unwrap()
            .to_string()
    };
    assert_eq!(help("description_inline"), "Description text");
    assert_eq!(
        help("description_file"),
        "Read the description from a file, or `-` for stdin"
    );
}

#[test]
fn byte_source_is_a_required_path() {
    let command = subcommand("submit");
    let path = command
        .get_arguments()
        .find(|a| a.get_id() == "path")
        .unwrap();
    assert!(path.is_positional());
    assert!(path.is_required_set());
    assert!(!path.is_allow_hyphen_values_set());
    assert_eq!(path.get_value_names().unwrap(), ["PATH"]);
    assert_eq!(
        path.get_help().unwrap().to_string(),
        "File, directory or `-` for stdin"
    );
}

#[test]
fn a_source_can_state_its_own_help() {
    let command = ByteSource::<ImportPath>::augment_args(Command::new("tool"));
    let path = command
        .get_arguments()
        .find(|a| a.get_id() == "path")
        .unwrap();
    assert_eq!(
        path.get_help().unwrap().to_string(),
        "JSON file to import, or `-` for stdin"
    );
}

#[test]
fn required_arguments_reject_absence() {
    for args in [
        &["positional", "BEL-1"][..],
        &["add"],
        &["submit"],
        &["short-positional"],
        &["short-title"],
    ] {
        assert_eq!(
            rejects(args),
            ErrorKind::MissingRequiredArgument,
            "{args:?}"
        );
    }
}

#[test]
fn inline_and_file_conflict_in_single_groups() {
    for args in [
        &["arg", "--description", "a", "--description-file", "f"][..],
        &["positional", "BEL-1", "a", "--body-file", "f"],
        &["positional", "BEL-1", "--body-file", "f", "a"],
        &["answer", "BEL-1", "a", "--answer-file", "f"],
    ] {
        assert_eq!(rejects(args), ErrorKind::ArgumentConflict, "{args:?}");
    }
}

#[test]
fn a_single_argument_cannot_repeat() {
    for args in [
        &["arg", "--description", "a", "--description", "b"][..],
        &["arg", "--description-file", "a", "--description-file", "b"],
        &["edit", "--title", "a", "--title", "b"],
    ] {
        assert_eq!(rejects(args), ErrorKind::ArgumentConflict, "{args:?}");
    }
}

#[test]
fn a_sibling_can_conflict_with_the_group() {
    for answer in [&["yes"][..], &["--answer-file", "f"]] {
        for sibling in [&["--accept"][..], &["--option", "1"]] {
            let args = [&["answer", "BEL-1"], answer, sibling].concat();
            assert_eq!(rejects(&args), ErrorKind::ArgumentConflict, "{args:?}");
        }
    }
    parse(&["answer", "BEL-1", "--accept"]);
    parse(&["answer", "BEL-1", "--option", "1"]);
}

#[test]
fn the_repeated_group_accepts_mixed_multiple_values() {
    let first = file("first", b"b");
    let second = file("second", b"d");
    let args = [
        "repeated",
        "--criterion",
        "a",
        "--criterion-file",
        &first,
        "--criterion",
        "c",
        "--criterion-file",
        &second,
    ];
    assert_eq!(
        resolve(&args, &mut piped(b"")).unwrap(),
        ["a", "b", "c", "d"]
    );
}

/// The types as `clap` arguments. `Cli::parse` further refuses a positional one
/// that looks like a long flag, which `tests/parse.rs` covers.
#[test]
fn every_text_form_accepts_hyphen_leading_values() {
    for value in ["-x", "--unknown", "- a list item", "--"] {
        for prefix in INLINE {
            // A bare `--` ends the options when it stands as a positional.
            let positional = !prefix.last().unwrap().starts_with("--");
            if value == "--" && positional {
                continue;
            }
            let args = with(prefix, value);
            assert_eq!(
                resolve(&args, &mut piped(b"")).unwrap(),
                [value],
                "{args:?}"
            );
        }
    }
    // A file flag takes a hyphen-leading path, which then fails to open.
    for prefix in FILE {
        let args = with(prefix, "-no-such-file");
        let error = resolve(&args, &mut piped(b"")).unwrap_err();
        assert!(
            matches!(error.cause, TextCause::Io(_)),
            "{args:?}: {error:?}"
        );
    }
}

#[test]
fn byte_source_rejects_a_hyphen_leading_path() {
    assert_eq!(rejects(&["submit", "-x"]), ErrorKind::UnknownArgument);
}

#[test]
fn known_flags_still_parse_as_flags_next_to_positional_text() {
    assert!(matches!(
        parse(&["positional", "BEL-1", "--json", "-x"]),
        Cli::Positional { json: true, .. }
    ));
    assert!(matches!(
        parse(&["positional", "BEL-1", "-x", "--json"]),
        Cli::Positional { json: true, .. }
    ));
    assert!(matches!(
        parse(&["answer", "BEL-1", "--json"]),
        Cli::Answer { json: true, .. }
    ));
    assert!(matches!(
        parse(&["add", "-x", "--json"]),
        Cli::Add { json: true, .. }
    ));
    assert!(matches!(
        parse(&["submit", "-", "--json"]),
        Cli::Submit { json: true, .. }
    ));
    assert_eq!(
        rejects(&["add", "--json"]),
        ErrorKind::MissingRequiredArgument
    );
}

/// A command made of `T` alone.
fn command_of<T: Args>() -> Command {
    T::augment_args(Command::new("tool"))
}

#[test]
fn an_update_requires_nothing_and_replaces_only_what_it_matches() {
    fn updated<T: Args>(first: &[&str], second: &[&str]) -> T {
        let matches = command_of::<T>()
            .try_get_matches_from([&["tool"], first].concat())
            .unwrap();
        let mut value = T::from_arg_matches(&matches).unwrap();
        let update = T::augment_args_for_update(Command::new("tool"));
        let matches = update
            .try_get_matches_from([&["tool"], second].concat())
            .unwrap();
        value.update_from_arg_matches(&matches).unwrap();
        value
    }
    let input = &mut piped(b"");
    let path = file("input", b"from file");

    let kept: PositionalText<Body> = updated(&["old"], &[]);
    assert_eq!(kept.resolve(input).unwrap(), "old");
    let replaced: PositionalText<Body> = updated(&["old"], &["--body-file", &path]);
    assert_eq!(replaced.resolve(input).unwrap(), "from file");
    let replaced: TextArg<Body> = updated(&["--body-file", &path], &["--body", "new"]);
    assert_eq!(replaced.resolve(input).unwrap().unwrap(), "new");
    let kept: OptionalPositionalText<Body> = updated(&["old"], &[]);
    assert_eq!(kept.resolve(input).unwrap().unwrap(), "old");
    let kept: RepeatedText<Body> = updated(&["--body", "old"], &[]);
    assert_eq!(kept.resolve(input).unwrap(), ["old"]);
    let replaced: RepeatedText<Body> = updated(&["--body", "old"], &["--body", "new"]);
    assert_eq!(replaced.resolve(input).unwrap(), ["new"]);
    let kept: TitlePositional<Title> = updated(&["old"], &[]);
    assert_eq!(kept.resolve(input).unwrap(), "old");
    let kept: TitleFlag<Title> = updated(&["--title", "old"], &[]);
    assert_eq!(kept.resolve(input).unwrap().unwrap(), "old");
    let kept: ByteSource = updated(&["old"], &[]);
    assert_eq!(kept.resolve(input, 0).unwrap(), Source::Path("old".into()));
    let replaced: ByteSource = updated(&["old"], &["new"]);
    assert_eq!(
        replaced.resolve(input, 0).unwrap(),
        Source::Path("new".into())
    );
}

#[test]
fn a_required_type_without_a_match_is_an_error_not_a_panic() {
    fn missing<T: Args + std::fmt::Debug>() {
        let matches = T::augment_args_for_update(Command::new("tool"))
            .try_get_matches_from(["tool"])
            .unwrap();
        let error = T::from_arg_matches(&matches).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
    }
    missing::<PositionalText<Body>>();
    missing::<TitlePositional<Title>>();
    missing::<ByteSource>();
}

macro_rules! shared_name_panics {
    ($($test:ident: $ty:ident, $name:literal, $kind:ident;)+) => {$(
        #[test]
        #[should_panic(expected = "is the id of a shared flag")]
        fn $test() {
            text_name!($ty, $name, "VALUE", "Help", MIB);
            command_of::<$kind<$ty>>();
        }
    )+};
}

shared_name_panics! {
    db_is_not_a_text_name: Db, "db", TextArg;
    json_is_not_a_text_name: Json, "json", PositionalText;
    text_is_not_a_text_name: Text, "text", OptionalPositionalText;
    role_is_not_a_text_name: Role, "role", RepeatedText;
    author_is_not_a_text_name: Author, "author", TitlePositional;
    session_is_not_a_text_name: Session, "session", TitleFlag;
}

/// The `Usage:` line of what the ordered `command` says instead of parsing
/// `args`.
fn usage_line(command: Command, args: &[&str]) -> String {
    let said = usage_in_typed_order(command)
        .try_get_matches_from([&["tool"], args].concat())
        .expect_err(&format!("{args:?} parsed"))
        .to_string();
    said.lines()
        .find(|line| line.starts_with("Usage: "))
        .unwrap_or_else(|| panic!("{args:?}: {said}"))
        .to_owned()
}

#[test]
fn a_usage_line_lists_a_text_after_the_positionals_before_it() {
    let typed = "Usage: tool positional [OPTIONS] <ID> <BODY|--body-file <PATH>>";
    for args in [
        &["positional", "--help"][..],
        &["help", "positional"],
        &["positional", "--bogus"],
        &["positional", "1", "text", "--body-file", "path"],
    ] {
        assert_eq!(usage_line(Cli::command(), args), typed, "{args:?}");
    }
}

#[test]
fn a_usage_line_that_is_in_order_is_left_to_clap() {
    let ordered = usage_in_typed_order(Cli::command());
    for command in ordered.get_subcommands() {
        assert_eq!(
            command.get_overridden_usage().is_some(),
            command.get_name() == "positional",
            "{}",
            command.get_name()
        );
    }
    assert_eq!(
        usage_line(Cli::command(), &["answer", "--help"]),
        "Usage: tool answer [OPTIONS] <ID> [TEXT]"
    );
}

#[test]
fn a_usage_line_lists_a_required_group_of_several_in_typed_order() {
    #[derive(Debug, Parser)]
    #[command(name = "tool")]
    enum Several {
        #[command(group = clap::ArgGroup::new("targets").required(true).multiple(true))]
        Multi {
            id: String,
            #[arg(group = "targets")]
            target: Option<String>,
            #[arg(long, group = "targets")]
            all: Option<String>,
        },
    }

    assert_eq!(
        usage_line(Several::command(), &["multi", "--help"]),
        "Usage: tool multi <ID> <TARGET|--all <ALL>>"
    );
}

/// A misordered command two levels down, among every other part of a line.
#[derive(Debug, Parser)]
#[command(name = "tool")]
enum Nested {
    #[command(subcommand)]
    Comment(Comment),
}

#[derive(Debug, clap::Subcommand)]
enum Comment {
    Add {
        id: String,
        #[arg(long, required = true)]
        kind: String,
        #[command(flatten)]
        body: PositionalText<Body>,
        extra: Option<String>,
    },
    #[command(override_usage = "tool comment own")]
    Own {
        id: String,
        #[command(flatten)]
        body: PositionalText<Body>,
    },
}

#[test]
fn a_nested_usage_line_keeps_every_part() {
    // Without an option to stand for, there is no `[OPTIONS]`.
    assert_eq!(
        usage_line(Nested::command(), &["comment", "add", "--help"]),
        "Usage: tool comment add --kind <KIND> <ID> <BODY|--body-file <PATH>> [EXTRA]"
    );
}

#[test]
fn a_usage_line_of_the_tool_is_kept() {
    assert_eq!(
        usage_line(Nested::command(), &["comment", "own", "--help"]),
        "Usage: tool comment own"
    );
}
