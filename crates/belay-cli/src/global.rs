//! The flags every tool shares.
//!
//! A tool declares its `GlobalArgs` type with
//! [`global_args!`](crate::global_args), flattens it into its root `clap`
//! command, then reads [`SharedArgs::values`]. The flags can be given at any
//! command level. A tool with a name for the human side also takes the
//! identity flags.

use std::marker::PhantomData;
use std::path::PathBuf;

use belay_core::{IdentityFlags, Role};
use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::parser::ValueSource;
use clap::{
    Arg, ArgAction, ArgMatches, Args, Command, FromArgMatches, error::ErrorKind, value_parser,
};

/// The ids of the shared flags, which no other argument may take.
pub(crate) const SHARED_FLAGS: [&str; 6] = ["db", "json", "text", "role", "author", "session"];

/// The value of `--role` for the agent side.
const AGENT: &str = "agent";

/// The values of the shared flags, as typed on the command line. A value that
/// only an environment variable supplies is absent: belay reads the variables
/// from the [`Env`](belay_core::Env) it is given, which also tells it which
/// source won.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Globals {
    pub db: Option<PathBuf>,
    pub json: bool,
    pub text: bool,
    /// `None` for a tool without a human role, which has no identity flags.
    pub identity: Option<IdentityFlags>,
}

/// The facts about a tool that shape its shared flags. Declare one with
/// [`global_args!`](crate::global_args).
pub trait GlobalFlags {
    /// The prefix of the tool's environment variables.
    const ENV_PREFIX: &'static str;
    /// The tool's own name for the human side, if it has one. It must not be
    /// `agent`.
    const HUMAN_ROLE: Option<&'static str>;
}

/// The shared flags of the tool `T`, to flatten into its root command.
#[derive(Debug, Clone)]
pub struct SharedArgs<T: GlobalFlags> {
    values: Globals,
    tool: PhantomData<T>,
}

impl<T: GlobalFlags> SharedArgs<T> {
    /// The flags the command line gave, at any command level.
    pub fn values(&self) -> Globals {
        self.values.clone()
    }
}

/// Declares `GlobalArgs`, the shared flags of one tool.
///
/// The argument is the tool's [`ToolInfo`](belay_core::ToolInfo) constant, the
/// one given to [`Cli::parse`](crate::Cli::parse), so that the flags and the
/// variables belay reads cannot disagree. For a tool without a
/// [`human_role`](belay_core::ToolInfo::human_role), `--role`, `--author` and
/// `--session` are absent. The macro also declares the marker type
/// `GlobalTool`, so a module can invoke it once.
///
/// ```
/// use belay_cli::global_args;
/// use belay_core::ToolInfo;
/// use clap::Parser;
///
/// const TOOL: ToolInfo = ToolInfo {
///     name: "demo",
///     env_prefix: "DEMO",
///     human_role: Some("human"),
///     version: "0",
/// };
///
/// global_args!(TOOL);
///
/// #[derive(Parser)]
/// struct Cli {
///     #[command(flatten)]
///     global: GlobalArgs,
/// }
///
/// let cli = Cli::try_parse_from(["demo", "--json"]).unwrap();
/// assert!(cli.global.values().json);
/// ```
#[macro_export]
macro_rules! global_args {
    ($tool:expr $(,)?) => {
        #[derive(Debug, Clone, Copy)]
        pub struct GlobalTool;

        impl $crate::GlobalFlags for GlobalTool {
            const ENV_PREFIX: &'static str = $tool.env_prefix;
            const HUMAN_ROLE: ::core::option::Option<&'static str> = $tool.human_role;
        }

        pub type GlobalArgs = $crate::SharedArgs<GlobalTool>;
    };
}

/// A flag that any command level accepts.
fn shared(id: &'static str) -> Arg {
    Arg::new(id).long(id).global(true)
}

/// A shared flag whose value can also come from `<PREFIX>_<VALUE_NAME>`. The
/// variable is not an `env` of the argument: `clap` would read the process
/// environment itself and reject an empty value, where belay reads the
/// variable from its [`Env`](belay_core::Env), in which empty is unset. A tool
/// does the same for its own flags with [`env_flag!`](crate::env_flag).
fn valued<T: GlobalFlags>(id: &'static str, value_name: &'static str, help: &'static str) -> Arg {
    shared(id)
        .value_name(value_name)
        .help(format!("{help} (`{}_{value_name}`)", T::ENV_PREFIX))
}

/// A switch for the output format `--<id>`. One variable chooses between the
/// two switches.
fn format_switch<T: GlobalFlags>(id: &'static str, label: &str) -> Arg {
    shared(id)
        .action(ArgAction::SetTrue)
        .help(format!("Print {label} (`{}_FORMAT={id}`)", T::ENV_PREFIX))
}

fn augment<T: GlobalFlags>(command: Command) -> Command {
    let command = command
        .arg(valued::<T>("db", "DB", "Database file").value_parser(value_parser!(PathBuf)))
        .arg(format_switch::<T>("json", "JSON").conflicts_with("text"))
        .arg(format_switch::<T>("text", "text"));
    let Some(human) = T::HUMAN_ROLE else {
        return command;
    };
    assert!(human != AGENT, "the human role cannot be named `{AGENT}`");
    let role = PossibleValuesParser::new([AGENT, human]).map(|value| {
        if value == AGENT {
            Role::Agent
        } else {
            Role::Human
        }
    });
    command
        .arg(valued::<T>("role", "ROLE", "The caller's role").value_parser(role))
        .arg(valued::<T>(
            "author",
            "AUTHOR",
            "Author name; defaults to the role name",
        ))
        .arg(valued::<T>(
            "session",
            "SESSION",
            "Session label; falls back to CLAUDE_CODE_SESSION_ID",
        ))
}

/// The value of the flag `id` if the command line gave it. `id` must be
/// defined.
fn typed<V: Clone + Send + Sync + 'static>(matches: &ArgMatches, id: &str) -> Option<V> {
    // A value typed at any level outranks the variable at every level.
    if matches.value_source(id) != Some(ValueSource::CommandLine) {
        return None;
    }
    matches.get_one::<V>(id).cloned()
}

/// Reads the flags from the matches of one command level, after `clap` has
/// copied the global ones to it.
fn read<T: GlobalFlags>(matches: &ArgMatches) -> Result<Globals, clap::Error> {
    let json = matches.get_flag("json");
    let text = matches.get_flag("text");
    // `clap` checks a conflict within one command level only, before it
    // merges global flags from the other levels.
    if json && text {
        return Err(clap::Error::raw(
            ErrorKind::ArgumentConflict,
            "the argument '--json' cannot be used with '--text'\n",
        ));
    }
    // `clap` panics on a read of an id that was never defined.
    let identity = T::HUMAN_ROLE.map(|_| IdentityFlags {
        role: typed(matches, "role"),
        author: typed(matches, "author"),
        session: typed(matches, "session"),
    });
    Ok(Globals {
        db: typed(matches, "db"),
        json,
        text,
        identity,
    })
}

impl<T: GlobalFlags> Args for SharedArgs<T> {
    fn augment_args(command: Command) -> Command {
        augment::<T>(command)
    }

    fn augment_args_for_update(command: Command) -> Command {
        augment::<T>(command)
    }
}

impl<T: GlobalFlags> FromArgMatches for SharedArgs<T> {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        Ok(Self {
            values: read::<T>(matches)?,
            tool: PhantomData,
        })
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        let new = read::<T>(matches)?;
        let old = &mut self.values;
        old.db = new.db.or(old.db.take());
        // A new format replaces both switches, so they cannot both end up set.
        if new.json || new.text {
            old.json = new.json;
            old.text = new.text;
        }
        if let (Some(old), Some(new)) = (&mut old.identity, new.identity) {
            old.role = new.role.or(old.role);
            old.author = new.author.or(old.author.take());
            old.session = new.session.or(old.session.take());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOOL: belay_core::ToolInfo = belay_core::ToolInfo {
        name: "belayt",
        env_prefix: "BELAYT",
        human_role: Some("human"),
        version: "0",
    };

    crate::global_args!(TOOL);

    #[test]
    fn shared_flag_ids_are_the_generated_ones() {
        let command = GlobalArgs::augment_args(Command::new("tool"));
        let ids: Vec<_> = command
            .get_arguments()
            .map(|arg| arg.get_id().as_str())
            .collect();
        assert_eq!(ids, SHARED_FLAGS);
    }
}
