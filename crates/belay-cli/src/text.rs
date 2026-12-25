//! Text arguments that can come from the command line, a file or standard
//! input.
//!
//! A tool flattens one of these types into its `clap` command for each long
//! text field, then calls `resolve` to get the text. The types keep the raw
//! `clap` values until then, so parsing never touches the file system or
//! standard input, and the input rules live here once.
//!
//! A positional text that looks like a long flag, `--word` or `--word=...`, is
//! a mistyped flag far more often than a text. [`Cli::parse`](crate::Cli::parse)
//! refuses it unless it follows `--`. Other text that starts with a hyphen, such
//! as `- item`, `-x` or `---`, needs no `--`. A `clap` parser used without
//! [`Cli`](crate::Cli) does not make this check.
//!
//! Each type registers an argument group whose id is [`TextName::NAME`], which
//! a sibling argument can name, as in `conflicts_with = "answer"`.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, IsTerminal, Read};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use belay_core::{Categorize, Category};
use clap::{
    Arg, ArgAction, ArgGroup, ArgMatches, Args, Command, FromArgMatches,
    builder::{StringValueParser, TypedValueParser},
    error::ErrorKind,
    value_parser,
};
use thiserror::Error;

use crate::global::SHARED_FLAGS;

/// One mebibyte, for [`TextName::LIMIT`].
pub const MIB: u64 = 1024 * 1024;

/// The value that stands for standard input.
const STDIN: &str = "-";

/// Names a text field. Declare one with [`text_name!`](crate::text_name).
pub trait TextName {
    /// The long flag or positional name, such as `description`. The file flag
    /// is `--<NAME>-file`. It must not be the id of a shared flag.
    const NAME: &'static str;
    /// The placeholder that help shows for an inline value.
    const VALUE_NAME: &'static str;
    /// The help for the inline value.
    const HELP: &'static str;
    /// The longest accepted text, in bytes.
    const LIMIT: u64;
}

/// Declares a unit struct that implements [`TextName`].
///
/// ```
/// use belay_cli::{MIB, text_name};
///
/// text_name!(Description, "description", "DESCRIPTION", "Description text", MIB);
/// ```
#[macro_export]
macro_rules! text_name {
    ($ty:ident, $name:literal, $value:literal, $help:literal, $limit:expr $(,)?) => {
        #[derive(Debug, Clone, Copy)]
        pub struct $ty;

        impl $crate::TextName for $ty {
            const NAME: &'static str = $name;
            const VALUE_NAME: &'static str = $value;
            const HELP: &'static str = $help;
            const LIMIT: u64 = $limit;
        }
    };
}

/// Standard input, which one command can read once.
pub struct Input {
    reader: Box<dyn Read>,
    is_terminal: bool,
    used: bool,
}

impl Input {
    /// The standard input of the process.
    pub fn stdin() -> Input {
        let stdin = io::stdin();
        let is_terminal = stdin.is_terminal();
        Self::from_reader(Box::new(stdin), is_terminal)
    }

    /// Reads from `r` in place of standard input. With `is_terminal`, reading
    /// is refused as it is for a terminal.
    pub fn from_reader(r: Box<dyn Read>, is_terminal: bool) -> Input {
        Input {
            reader: r,
            is_terminal,
            used: false,
        }
    }

    /// Hands out the reader to the first argument that asks for it.
    fn claim(&mut self) -> Result<&mut dyn Read, TextCause> {
        if self.used {
            return Err(TextCause::SecondStdin);
        }
        self.used = true;
        if self.is_terminal {
            return Err(TextCause::Terminal);
        }
        Ok(&mut self.reader)
    }
}

/// A text argument or a [`ByteSource`] that could not be resolved. Its text is
/// the argument name; belay appends the [`TextCause`] as the cause.
#[derive(Debug, Error)]
#[error("{field}")]
pub struct TextError {
    /// The argument: [`TextName::NAME`], or `path` for a [`ByteSource`].
    pub field: &'static str,
    #[source]
    pub cause: TextCause,
}

impl TextError {
    fn new(field: &'static str, cause: TextCause) -> Self {
        Self { field, cause }
    }
}

impl Categorize for TextError {
    fn category(&self) -> Category {
        self.cause.category()
    }
}

/// Why a text argument could not be resolved.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum TextCause {
    #[error("cannot read standard input from a terminal")]
    Terminal,
    #[error("standard input can be read only once")]
    SecondStdin,
    #[error("the input is empty")]
    Empty,
    #[error("the input is not valid UTF-8")]
    NotUtf8,
    #[error("the input is over the size limit")]
    TooLong,
    #[error("cannot read the input")]
    Io(#[source] io::Error),
}

impl Categorize for TextCause {
    fn category(&self) -> Category {
        match self {
            Self::NotUtf8 | Self::TooLong => Category::Invalid,
            Self::Terminal | Self::SecondStdin | Self::Empty | Self::Io(_) => Category::Usage,
        }
    }
}

/// Reads at most `max` bytes, so an endless source cannot exhaust memory.
fn read_up_to(reader: impl Read, max: u64) -> Result<Vec<u8>, TextCause> {
    let mut bytes = Vec::new();
    reader
        .take(max)
        .read_to_end(&mut bytes)
        .map_err(TextCause::Io)?;
    Ok(bytes)
}

fn check_length(bytes: &[u8], limit: u64) -> Result<(), TextCause> {
    if bytes.len() as u64 > limit {
        return Err(TextCause::TooLong);
    }
    Ok(())
}

/// Applies the rules for text from standard input or a file.
fn read_text(reader: impl Read, limit: u64) -> Result<String, TextCause> {
    // Room for the limit, a stripped `\r\n` and one byte that shows overflow.
    let mut bytes = read_up_to(reader, limit.saturating_add(3))?;
    if bytes.ends_with(b"\n") {
        bytes.pop();
        if bytes.ends_with(b"\r") {
            bytes.pop();
        }
    }
    // Judged after the strip: a lone newline is empty, so these sources never
    // yield an empty string.
    if bytes.is_empty() {
        return Err(TextCause::Empty);
    }
    // Length first: a read cut inside a character is too long, not bad UTF-8.
    check_length(&bytes, limit)?;
    String::from_utf8(bytes).map_err(|_| TextCause::NotUtf8)
}

/// An inline value as `clap` holds it. A type of its own, so that belay's
/// arguments are told apart from a tool's, whatever their ids.
#[derive(Debug, Clone)]
struct InlineText(String);

/// One occurrence of a text argument, as `clap` parsed it.
#[derive(Debug, Clone)]
enum Raw {
    Inline(String),
    File(PathBuf),
}

impl Raw {
    fn read(self, input: &mut Input, limit: u64) -> Result<String, TextCause> {
        match self {
            Raw::Inline(value) if value == STDIN => read_text(input.claim()?, limit),
            Raw::Inline(value) => {
                check_length(value.as_bytes(), limit)?;
                Ok(value)
            }
            Raw::File(path) if path.as_os_str() == STDIN => read_text(input.claim()?, limit),
            Raw::File(path) => File::open(&path)
                .map_err(TextCause::Io)
                .and_then(|file| read_text(file, limit))
                .map_err(|error| match error {
                    TextCause::Io(source) => TextCause::Io(io::Error::new(
                        source.kind(),
                        format!("{}: {source}", path.display()),
                    )),
                    other => other,
                }),
        }
    }
}

fn inline_id<N: TextName>() -> String {
    format!("{}_inline", N::NAME)
}

fn file_id<N: TextName>() -> String {
    format!("{}_file", N::NAME)
}

/// Whether `value` reads as a long flag: `--`, a name, then nothing or `=`.
fn is_flag_shaped(value: &str) -> bool {
    value.strip_prefix("--").is_some_and(|rest| {
        let name = rest.split_once('=').map_or(rest, |(name, _)| name);
        name.starts_with(char::is_alphanumeric)
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    })
}

/// Refuses a positional text that looks like a long flag and did not follow
/// `--`. `clap` takes an unknown flag as the value of a positional that allows
/// hyphens, so a mistyped flag would be stored as the text.
///
/// `escaped` holds the arguments after `--`, and `matches` those of `command`.
/// `clap` does not say which values followed `--`, so each value is looked up
/// there, and found only once.
pub(crate) fn check_positional_text(
    command: &mut Command,
    matches: &ArgMatches,
    escaped: &mut Vec<OsString>,
) -> Result<(), clap::Error> {
    let refused = command
        .get_arguments()
        .filter(|arg| arg.is_positional())
        // Another type, so not one of belay's texts.
        .filter_map(|arg| {
            let value = matches.try_get_one::<InlineText>(arg.get_id().as_str());
            value.ok().flatten().map(|text| &text.0)
        })
        .filter(|value| is_flag_shaped(value))
        .find(
            |value| match escaped.iter().position(|arg| arg == value.as_str()) {
                Some(index) => {
                    escaped.swap_remove(index);
                    false
                }
                None => true,
            },
        );
    if let Some(value) = refused {
        let message = format!(
            "unexpected argument '{value}' found\n\n  \
             tip: to pass '{value}' as text, put it after '--' and every flag"
        );
        return Err(clap::Error::raw(ErrorKind::UnknownArgument, message).format(command));
    }
    if let Some((name, matches)) = matches.subcommand()
        && let Some(command) = command.find_subcommand_mut(name)
    {
        check_positional_text(command, matches, escaped)?;
    }
    Ok(())
}

/// The inline value as a positional. A flag adds `long` to it.
fn positional_arg<N: TextName>() -> Arg {
    Arg::new(inline_id::<N>())
        .value_name(N::VALUE_NAME)
        .help(N::HELP)
        .value_parser(StringValueParser::new().map(InlineText))
        .allow_hyphen_values(true)
}

fn flag_arg<N: TextName>() -> Arg {
    positional_arg::<N>().long(N::NAME)
}

fn file_arg<N: TextName>() -> Arg {
    Arg::new(file_id::<N>())
        .long(format!("{}-file", N::NAME))
        .value_name("PATH")
        // Built from the name: a tool's `HELP` may describe stdin itself.
        .help(format!(
            "Read the {} from a file, or `-` for stdin",
            N::NAME
        ))
        .value_parser(value_parser!(PathBuf))
        .allow_hyphen_values(true)
}

fn inline_value<N: TextName>(matches: &ArgMatches) -> Option<Raw> {
    matches
        .get_one::<InlineText>(&inline_id::<N>())
        .map(|text| Raw::Inline(text.0.clone()))
}

/// The value of whichever argument of a flag-and-file pair was given. The
/// group lets `clap` accept only one of them.
fn single_value<N: TextName>(matches: &ArgMatches) -> Option<Raw> {
    inline_value::<N>(matches).or_else(|| {
        matches
            .get_one::<PathBuf>(&file_id::<N>())
            .cloned()
            .map(Raw::File)
    })
}

/// The values of one argument, each with its position on the command line.
fn indexed<'a, T: Clone + Send + Sync + 'static>(
    matches: &'a ArgMatches,
    id: &str,
    raw: fn(T) -> Raw,
) -> impl Iterator<Item = (usize, Raw)> + 'a {
    let indices = matches.indices_of(id).into_iter().flatten();
    let values = matches.get_many::<T>(id).into_iter().flatten();
    indices.zip(values.cloned().map(raw))
}

/// What differs between the text types as `clap` arguments. `clap_traits!`
/// turns it into the `clap` traits, which a blanket impl cannot do.
trait Shape: Sized {
    /// Whether the group accepts more than one value.
    const MULTIPLE: bool = false;

    /// Whether a required group's one argument is marked required itself, so
    /// that help shows it as `<NAME>`. A type with a file flag cannot, because
    /// the file flag can stand in for the argument.
    const SOLE_ARG: bool = false;

    fn args() -> Vec<Arg>;

    /// The value when no argument was given, `None` if one is required.
    fn absent() -> Option<Self>;

    /// The value from the matches, `None` if no argument was given.
    fn present(matches: &ArgMatches) -> Option<Self>;
}

/// Adds the arguments of `S` and their group. An update requires nothing.
fn augment<N: TextName, S: Shape>(command: Command, update: bool) -> Command {
    assert!(
        !SHARED_FLAGS.contains(&N::NAME),
        "text name `{}` is the id of a shared flag",
        N::NAME
    );
    let required = !update && S::absent().is_none();
    let mut args = S::args();
    if S::SOLE_ARG {
        args = args.into_iter().map(|arg| arg.required(required)).collect();
    }
    let group = ArgGroup::new(N::NAME)
        .args(args.iter().map(|arg| arg.get_id().clone()))
        .required(required)
        .multiple(S::MULTIPLE);
    command.args(args).group(group)
}

macro_rules! clap_traits {
    ($($ty:ident),+) => {$(
        impl<N: TextName> Args for $ty<N> {
            fn group_id() -> Option<clap::Id> {
                Some(clap::Id::from(N::NAME))
            }

            fn augment_args(command: Command) -> Command {
                augment::<N, Self>(command, false)
            }

            fn augment_args_for_update(command: Command) -> Command {
                augment::<N, Self>(command, true)
            }
        }

        impl<N: TextName> FromArgMatches for $ty<N> {
            fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
                Self::present(matches).or_else(Self::absent).ok_or_else(|| {
                    clap::Error::raw(
                        ErrorKind::MissingRequiredArgument,
                        format!("the `{}` argument is required\n", N::NAME),
                    )
                })
            }

            fn update_from_arg_matches(
                &mut self,
                matches: &ArgMatches,
            ) -> Result<(), clap::Error> {
                if let Some(new) = Self::present(matches) {
                    *self = new;
                }
                Ok(())
            }
        }
    )+};
}

clap_traits!(
    TextArg,
    PositionalText,
    OptionalPositionalText,
    RepeatedText,
    TitlePositional,
    TitleFlag
);

/// Optional text: `--<name>` or `--<name>-file`.
#[derive(Debug, Clone)]
pub struct TextArg<N: TextName> {
    value: Option<Raw>,
    name: PhantomData<N>,
}

impl<N: TextName> TextArg<N> {
    pub fn resolve(self, input: &mut Input) -> Result<Option<String>, TextError> {
        self.value
            .map(|raw| raw.read(input, N::LIMIT))
            .transpose()
            .map_err(|cause| TextError::new(N::NAME, cause))
    }

    fn new(value: Option<Raw>) -> Self {
        Self {
            value,
            name: PhantomData,
        }
    }
}

impl<N: TextName> Shape for TextArg<N> {
    fn args() -> Vec<Arg> {
        vec![flag_arg::<N>(), file_arg::<N>()]
    }

    fn absent() -> Option<Self> {
        Some(Self::new(None))
    }

    fn present(matches: &ArgMatches) -> Option<Self> {
        single_value::<N>(matches).map(|raw| Self::new(Some(raw)))
    }
}

/// Required text: a positional or `--<name>-file`.
///
/// Declare it after every other positional, so at most one of these types in a
/// command. `--<name>-file` does not fill the positional's place: a word meant
/// for a later positional goes to this one, and the call fails as a conflict.
#[derive(Debug, Clone)]
pub struct PositionalText<N: TextName> {
    value: Raw,
    name: PhantomData<N>,
}

impl<N: TextName> PositionalText<N> {
    pub fn resolve(self, input: &mut Input) -> Result<String, TextError> {
        self.value
            .read(input, N::LIMIT)
            .map_err(|cause| TextError::new(N::NAME, cause))
    }
}

impl<N: TextName> Shape for PositionalText<N> {
    fn args() -> Vec<Arg> {
        vec![positional_arg::<N>(), file_arg::<N>()]
    }

    fn absent() -> Option<Self> {
        None
    }

    fn present(matches: &ArgMatches) -> Option<Self> {
        single_value::<N>(matches).map(|value| Self {
            value,
            name: PhantomData,
        })
    }
}

/// Optional text: a positional or `--<name>-file`.
///
/// Declare it after every other positional, so at most one of these types in a
/// command. `--<name>-file` does not fill the positional's place: a word meant
/// for a later positional goes to this one, and the call fails as a conflict.
#[derive(Debug, Clone)]
pub struct OptionalPositionalText<N: TextName> {
    value: Option<Raw>,
    name: PhantomData<N>,
}

impl<N: TextName> OptionalPositionalText<N> {
    pub fn resolve(self, input: &mut Input) -> Result<Option<String>, TextError> {
        self.value
            .map(|raw| raw.read(input, N::LIMIT))
            .transpose()
            .map_err(|cause| TextError::new(N::NAME, cause))
    }

    fn new(value: Option<Raw>) -> Self {
        Self {
            value,
            name: PhantomData,
        }
    }
}

impl<N: TextName> Shape for OptionalPositionalText<N> {
    fn args() -> Vec<Arg> {
        vec![positional_arg::<N>(), file_arg::<N>()]
    }

    fn absent() -> Option<Self> {
        Some(Self::new(None))
    }

    fn present(matches: &ArgMatches) -> Option<Self> {
        single_value::<N>(matches).map(|raw| Self::new(Some(raw)))
    }
}

/// Any number of texts: `--<name>` and `--<name>-file`, each repeatable.
#[derive(Debug, Clone)]
pub struct RepeatedText<N: TextName> {
    /// In command line order, across both flags.
    values: Vec<Raw>,
    name: PhantomData<N>,
}

impl<N: TextName> RepeatedText<N> {
    /// The texts in command line order. [`TextName::LIMIT`] applies to each
    /// one.
    pub fn resolve(self, input: &mut Input) -> Result<Vec<String>, TextError> {
        self.values
            .into_iter()
            .map(|raw| raw.read(input, N::LIMIT))
            .collect::<Result<_, _>>()
            .map_err(|cause| TextError::new(N::NAME, cause))
    }

    fn new(values: Vec<Raw>) -> Self {
        Self {
            values,
            name: PhantomData,
        }
    }
}

impl<N: TextName> Shape for RepeatedText<N> {
    const MULTIPLE: bool = true;

    fn args() -> Vec<Arg> {
        vec![
            flag_arg::<N>().action(ArgAction::Append),
            file_arg::<N>().action(ArgAction::Append),
        ]
    }

    fn absent() -> Option<Self> {
        Some(Self::new(Vec::new()))
    }

    fn present(matches: &ArgMatches) -> Option<Self> {
        let inline = |text: InlineText| Raw::Inline(text.0);
        let mut values: Vec<_> = indexed(matches, &inline_id::<N>(), inline)
            .chain(indexed(matches, &file_id::<N>(), Raw::File))
            .collect();
        values.sort_by_key(|&(index, _)| index);
        (!values.is_empty()).then(|| Self::new(values.into_iter().map(|(_, raw)| raw).collect()))
    }
}

/// A required title: a positional that is the text or `-`. It has no file
/// flag.
#[derive(Debug, Clone)]
pub struct TitlePositional<N: TextName> {
    value: Raw,
    name: PhantomData<N>,
}

impl<N: TextName> TitlePositional<N> {
    pub fn resolve(self, input: &mut Input) -> Result<String, TextError> {
        self.value
            .read(input, N::LIMIT)
            .map_err(|cause| TextError::new(N::NAME, cause))
    }
}

impl<N: TextName> Shape for TitlePositional<N> {
    const SOLE_ARG: bool = true;

    fn args() -> Vec<Arg> {
        vec![positional_arg::<N>()]
    }

    fn absent() -> Option<Self> {
        None
    }

    fn present(matches: &ArgMatches) -> Option<Self> {
        inline_value::<N>(matches).map(|value| Self {
            value,
            name: PhantomData,
        })
    }
}

/// An optional title: `--<name>` with the text or `-`. It has no file flag.
#[derive(Debug, Clone)]
pub struct TitleFlag<N: TextName> {
    value: Option<Raw>,
    name: PhantomData<N>,
}

impl<N: TextName> TitleFlag<N> {
    pub fn resolve(self, input: &mut Input) -> Result<Option<String>, TextError> {
        self.value
            .map(|raw| raw.read(input, N::LIMIT))
            .transpose()
            .map_err(|cause| TextError::new(N::NAME, cause))
    }

    fn new(value: Option<Raw>) -> Self {
        Self {
            value,
            name: PhantomData,
        }
    }
}

impl<N: TextName> Shape for TitleFlag<N> {
    fn args() -> Vec<Arg> {
        vec![flag_arg::<N>()]
    }

    fn absent() -> Option<Self> {
        Some(Self::new(None))
    }

    fn present(matches: &ArgMatches) -> Option<Self> {
        inline_value::<N>(matches).map(|raw| Self::new(Some(raw)))
    }
}

/// The help sentence of a [`ByteSource`] argument. Declare one with
/// [`source_help!`](crate::source_help).
///
/// A `ByteSource` reads a path the same way whatever it holds, but what the
/// caller passes is the tool's business. Where the default describes something
/// else, the type states its own sentence rather than leave a lie in `--help`.
pub trait SourceHelp {
    /// The help shown under `PATH`. The default suits a file or standard input
    /// read as bytes, and a directory of them.
    const HELP: &'static str = "File, directory or `-` for stdin";
}

/// A tool that says nothing about the help of its [`ByteSource`], which shows
/// the default sentence.
impl SourceHelp for () {}

/// Declares a unit struct that states the help of a [`ByteSource`] argument.
///
/// ```
/// use belay_cli::{ByteSource, SourceHelp, source_help};
/// use clap::{Args, Command};
///
/// source_help!(ImportPath, "JSON file to import, or `-` for stdin");
///
/// // A command holds the field `source: ByteSource<ImportPath>`.
/// let command = ByteSource::<ImportPath>::augment_args(Command::new("tool"));
/// let path = command.get_arguments().find(|a| a.get_id() == "path").unwrap();
/// assert_eq!(
///     path.get_help().unwrap().to_string(),
///     <ImportPath as SourceHelp>::HELP
/// );
/// ```
#[macro_export]
macro_rules! source_help {
    ($ty:ident, $help:literal $(,)?) => {
        #[derive(Debug, Clone, Copy)]
        pub struct $ty;

        impl $crate::SourceHelp for $ty {
            const HELP: &'static str = $help;
        }
    };
}

/// A required `PATH` positional for content taken as raw bytes: a file, a
/// directory or `-` for standard input.
///
/// [`is_stdin`](Self::is_stdin) and [`path`](Self::path) say what the argument
/// is without reading anything, so a command can refuse a `-` that is missing a
/// companion flag before it drains a producer's pipe.
///
/// `H` states the help the argument shows; the default is the plain sentence.
/// Unlike the text types, this one takes no [`TextName`]: the argument is always
/// `PATH`, and `resolve` takes the limit as an argument.
///
/// Its argument group, `byte_source`, lets a command flatten an
/// `Option<ByteSource>`. That does not make `PATH` optional: `clap` still
/// requires it, as it does for any required argument of a flattened `Option`.
#[derive(Debug, Clone)]
pub struct ByteSource<H: SourceHelp = ()> {
    path: PathBuf,
    help: PhantomData<H>,
}

/// Where the content of a [`ByteSource`] is.
///
/// Closed: the content is on standard input or at a path, and nothing else.
#[derive(Debug, PartialEq, Eq)]
pub enum Source {
    /// The bytes of standard input, unchanged and possibly empty.
    Stdin(Vec<u8>),
    /// A path for the tool to read. It has not been checked.
    Path(PathBuf),
}

impl<H: SourceHelp> ByteSource<H> {
    const ID: &'static str = "path";
    const GROUP: &'static str = "byte_source";

    /// Whether the path is `-`, so that [`resolve`](Self::resolve) would read
    /// standard input. Asking costs nothing, whereas resolving reads the whole
    /// stream up to the limit. A command whose other arguments must be right
    /// before standard input is touched checks this first.
    pub fn is_stdin(&self) -> bool {
        self.path.as_os_str() == STDIN
    }

    /// The path as the caller wrote it, `-` for standard input included. It has
    /// not been opened or checked.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads standard input, up to `limit` bytes, if the path is `-`.
    pub fn resolve(self, input: &mut Input, limit: u64) -> Result<Source, TextError> {
        if !self.is_stdin() {
            return Ok(Source::Path(self.path));
        }
        let mut read = || {
            let bytes = read_up_to(input.claim()?, limit.saturating_add(1))?;
            check_length(&bytes, limit)?;
            Ok(Source::Stdin(bytes))
        };
        read().map_err(|cause| TextError::new(Self::ID, cause))
    }

    fn arg() -> Arg {
        Arg::new(Self::ID)
            .value_name("PATH")
            .help(H::HELP)
            .value_parser(value_parser!(PathBuf))
    }
}

impl<H: SourceHelp> Args for ByteSource<H> {
    fn group_id() -> Option<clap::Id> {
        Some(clap::Id::from(Self::GROUP))
    }

    fn augment_args(command: Command) -> Command {
        command
            .arg(Self::arg().required(true))
            .group(ArgGroup::new(Self::GROUP).arg(Self::ID))
    }

    fn augment_args_for_update(command: Command) -> Command {
        command
            .arg(Self::arg())
            .group(ArgGroup::new(Self::GROUP).arg(Self::ID))
    }
}

impl<H: SourceHelp> FromArgMatches for ByteSource<H> {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        match matches.get_one::<PathBuf>(Self::ID) {
            Some(path) => Ok(Self {
                path: path.clone(),
                help: PhantomData,
            }),
            None => Err(clap::Error::raw(
                ErrorKind::MissingRequiredArgument,
                "the `PATH` argument is required\n",
            )),
        }
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        if let Some(path) = matches.get_one::<PathBuf>(Self::ID) {
            self.path.clone_from(path);
        }
        Ok(())
    }
}
