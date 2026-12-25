//! A tool's own flags, whose values can also come from the environment.
//!
//! The shared flags read their variables inside belay. A tool has these types
//! for its own flags: declare the flag as an `Option` without `clap`'s `env`,
//! name it once with [`env_flag!`](crate::env_flag), and settle its value with
//! [`stated`](crate::stated) or [`stated_with`](crate::stated_with). `clap`
//! must not read the process environment: it rejects a variable that is set
//! but empty, where belay counts an empty variable as unset.

use std::error::Error;
use std::fmt::Display;
use std::str::FromStr;

use belay_core::{Categorize, Category, Env, ToolInfo};
use thiserror::Error;

use crate::global::SHARED_FLAGS;

/// Names one of a tool's own flags that has an environment variable. Declare
/// one with [`env_flag!`](crate::env_flag).
pub trait EnvFlag {
    /// The long flag, such as `port`. It must not be the name of a shared flag.
    const NAME: &'static str;
    /// The suffix of the variable, as in `<PREFIX>_<SUFFIX>`. This is also the
    /// placeholder the flag shows in help.
    const SUFFIX: &'static str;
}

/// Declares a unit struct that implements [`EnvFlag`].
///
/// ```
/// use belay_cli::env_flag;
///
/// env_flag!(Port, "port", "PORT");
/// ```
#[macro_export]
macro_rules! env_flag {
    ($ty:ident, $name:literal, $suffix:literal $(,)?) => {
        #[derive(Debug, Clone, Copy)]
        pub struct $ty;

        impl $crate::EnvFlag for $ty {
            const NAME: &'static str = $name;
            const SUFFIX: &'static str = $suffix;
        }
    };
}

/// The variable of `F` for `tool`, such as `MYTOOL_PORT`. Name the flag's help
/// with this, so that the text cannot drift from the lookup.
pub fn variable<F: EnvFlag>(tool: &ToolInfo) -> String {
    assert!(
        !SHARED_FLAGS.contains(&F::NAME),
        "flag name `{}` is the name of a shared flag",
        F::NAME
    );
    format!("{}_{suffix}", tool.env_prefix, suffix = F::SUFFIX)
}

/// The value of the flag `F`: `given` when the command line gave the flag, else
/// `<PREFIX>_<SUFFIX>` read through `env`, where a variable that is set but
/// empty counts as unset. `None` when neither did.
///
/// The value on the command line reaches the tool unchanged, empty included: it
/// is the caller's own statement, which outranks the variable. Parsing the
/// variable needs the value type to implement [`FromStr`], which covers the
/// types `clap` parses by default. A `ValueEnum` does not: give its parser to
/// [`stated_with`].
///
/// The variable must be UTF-8, also for a `PathBuf`, which the flag itself
/// takes in any bytes. For such a path, read
/// [`Env::get_os`] with the name from [`variable`].
///
/// ```
/// use belay_cli::{env_flag, stated};
/// use belay_core::{Env, ToolInfo};
///
/// env_flag!(Port, "port", "PORT");
///
/// const TOOL: ToolInfo = ToolInfo {
///     name: "mytool",
///     env_prefix: "MYTOOL",
///     human_role: None,
///     version: "0",
/// };
/// let mut env = Env::default();
/// env.vars.insert("MYTOOL_PORT".into(), "8123".into());
///
/// // The command line was silent, so the variable answers.
/// assert_eq!(stated::<Port, u16>(None, &TOOL, &env).unwrap(), Some(8123));
/// // The flag outranks it.
/// assert_eq!(
///     stated::<Port, u16>(Some(7878), &TOOL, &env).unwrap(),
///     Some(7878)
/// );
/// // An empty variable is unset.
/// env.vars.insert("MYTOOL_PORT".into(), "".into());
/// assert_eq!(stated::<Port, u16>(None, &TOOL, &env).unwrap(), None);
/// ```
///
/// # Errors
///
/// [`FlagError`] when the variable holds a value the flag would not take.
pub fn stated<F: EnvFlag, V>(
    given: Option<V>,
    tool: &ToolInfo,
    env: &Env,
) -> Result<Option<V>, FlagError>
where
    V: FromStr,
    <V as FromStr>::Err: Display + Error + Send + Sync + 'static,
{
    stated_with::<F, V, _>(given, tool, env, str::parse)
}

/// [`stated`] for a value that `parse` reads from the variable's text, such as
/// a `ValueEnum`.
///
/// ```
/// use belay_cli::{env_flag, stated_with};
/// use belay_core::{Env, ToolInfo};
/// use clap::ValueEnum;
///
/// #[derive(Debug, Clone, PartialEq, ValueEnum)]
/// enum Color {
///     Red,
///     Green,
/// }
///
/// env_flag!(Paint, "color", "COLOR");
///
/// const TOOL: ToolInfo = ToolInfo {
///     name: "mytool",
///     env_prefix: "MYTOOL",
///     human_role: None,
///     version: "0",
/// };
/// let mut env = Env::default();
/// env.vars.insert("MYTOOL_COLOR".into(), "green".into());
///
/// let color = stated_with::<Paint, Color, _>(None, &TOOL, &env, |text| {
///     Color::from_str(text, false)
/// });
/// assert_eq!(color.unwrap(), Some(Color::Green));
/// ```
///
/// # Errors
///
/// [`FlagError`] when the variable is not UTF-8 or `parse` refuses it.
pub fn stated_with<F: EnvFlag, V, E>(
    given: Option<V>,
    tool: &ToolInfo,
    env: &Env,
    parse: impl FnOnce(&str) -> Result<V, E>,
) -> Result<Option<V>, FlagError>
where
    E: Into<Box<dyn Error + Send + Sync>>,
{
    if given.is_some() {
        return Ok(given);
    }
    let variable = variable::<F>(tool);
    let Some(raw) = env.get_os(&variable) else {
        return Ok(None);
    };
    let Some(text) = raw.to_str() else {
        return Err(FlagError::new(variable, FlagCause::NotUtf8));
    };
    match parse(text) {
        Ok(value) => Ok(Some(value)),
        Err(source) => Err(FlagError::new(
            variable,
            FlagCause::BadValue {
                value: text.to_owned(),
                source: source.into(),
            },
        )),
    }
}

/// A flag's environment variable holds a value that cannot be used. Its text is
/// the variable; belay appends the [`FlagCause`] as the cause, so the whole
/// reads `MYTOOL_PORT: the value "not-a-port" is not valid`.
#[derive(Debug, Error)]
#[error("{variable}")]
pub struct FlagError {
    /// The variable, such as `MYTOOL_PORT`.
    pub variable: String,
    #[source]
    pub cause: FlagCause,
}

impl FlagError {
    fn new(variable: String, cause: FlagCause) -> Self {
        Self { variable, cause }
    }
}

impl Categorize for FlagError {
    fn category(&self) -> Category {
        Category::Usage
    }
}

/// Why a flag's variable cannot be used.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum FlagCause {
    #[error("the value is not valid UTF-8")]
    NotUtf8,
    #[error("the value {value:?} is not valid")]
    BadValue {
        value: String,
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
}

impl Categorize for FlagCause {
    fn category(&self) -> Category {
        Category::Usage
    }
}
