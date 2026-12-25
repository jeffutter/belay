//! From the process to a parsed command: the argument and environment sources,
//! and [`Cli`], which holds what one call settled before its command runs.

use std::cell::RefCell;
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use belay_core::{
    Caller, Category, Env, ErrorBody, Format, FormatReason, IdentityFlags, ResolveError, Role,
    RoleReason, Style, ToolInfo, decide, resolve,
};
use clap::error::ErrorKind;

use crate::output::{deliver, print_error};
use crate::progress::Display;
use crate::text::check_positional_text;
use crate::{CliError, Globals, usage_in_typed_order};

/// The root `clap` command of a tool.
pub trait Parsed: clap::Parser {
    /// The shared flags, from
    /// [`SharedArgs::values`](crate::SharedArgs::values).
    fn globals(&self) -> Globals;
}

/// One call of a tool: its flags, its caller, and where and how it writes.
pub struct Cli {
    tool: &'static ToolInfo,
    env: Env,
    globals: Globals,
    format: (Format, FormatReason),
    caller: Option<Caller>,
    /// The format of what goes to standard error.
    pub(crate) error_format: Format,
    pub(crate) out: RefCell<Box<dyn Write>>,
    pub(crate) err: RefCell<Box<dyn Write>>,
    /// Every progress bar of the call, drawn on standard error or hidden.
    pub(crate) display: Display,
}

impl Cli {
    /// Parses `args`, whose first item is the program name, into the tool's root
    /// command `A`, and settles the output format and the caller.
    ///
    /// The identity and the format come from `env`; `clap` does not read the
    /// process environment. A tool passes [`args_from_process`] and
    /// [`env_from_process`].
    ///
    /// # Errors
    ///
    /// The status to end the process with, when there is no command to run. What
    /// the caller needs to know has been written: help or the version, or why
    /// the call is wrong.
    pub fn parse<A: Parsed>(
        tool: &'static ToolInfo,
        args: Vec<OsString>,
        env: Env,
    ) -> Result<(Cli, A), ExitCode> {
        // The format of a failure to parse or to resolve, read from the raw
        // arguments because there may be no parsed ones.
        let raw = scan(A::command(), &args);
        let early = decide(raw.json, raw.text, tool, &env, env.stderr_tty)
            .map_or(Format::Json, |(format, _)| format);
        let mut escaped = raw.escaped.to_vec();

        // What `A::try_parse_from` does, over the command with its usage lines
        // put in order.
        let mut command = usage_in_typed_order(A::command());
        let parsed = command
            .try_get_matches_from_mut(args)
            .and_then(|mut matches| {
                check_positional_text(&mut command, &matches, &mut escaped)?;
                A::from_arg_matches_mut(&mut matches).map_err(|error| error.format(&mut command))
            })
            .map_err(|error| reject(&error, early, &env))?;
        let globals = parsed.globals();
        let settle = || -> Result<_, ResolveError> {
            let decide = |is_tty| decide(globals.json, globals.text, tool, &env, is_tty);
            let format = decide(env.stdout_tty)?;
            let (error_format, _) = decide(env.stderr_tty)?;
            let flags = globals.identity.clone().unwrap_or_default();
            check_identity_variables(tool, &env)?;
            let caller = resolve(tool, &flags, &env, true)?;
            Ok((format, error_format, caller))
        };
        let (format, error_format, caller) = settle().map_err(|error| {
            print_error(&mut io::stderr(), early, &ErrorBody::new(&error));
            ExitCode::from(Category::Usage.exit())
        })?;

        let display = crate::progress::display(crate::progress::visible(&env, error_format));
        let cli = Cli {
            tool,
            env,
            globals,
            format,
            caller,
            error_format,
            out: RefCell::new(Box::new(io::stdout())),
            err: RefCell::new(Box::new(io::stderr())),
            display,
        };
        Ok((cli, parsed))
    }

    pub fn tool(&self) -> &'static ToolInfo {
        self.tool
    }

    pub fn env(&self) -> &Env {
        &self.env
    }

    pub fn globals(&self) -> &Globals {
        &self.globals
    }

    /// The format of results, and why it was chosen.
    pub fn format(&self) -> (Format, FormatReason) {
        self.format
    }

    /// How text results may be decorated: in colour on a terminal, unless
    /// `NO_COLOR` is set.
    pub fn style(&self) -> Style {
        Style::from_env(&self.env)
    }

    /// Who is calling. `None` for a tool without a human role.
    pub fn caller(&self) -> Option<&Caller> {
        self.caller.as_ref()
    }

    /// Who is calling, with the role forced to `role` whatever the flag, the
    /// variable, a marker or the terminals said. The author is the flag or the
    /// variable if one was stated, else the label of `role`; the session is
    /// as in [`Cli::caller`]. The reason is [`RoleReason::Forced`]. `None` for a
    /// tool without a human role.
    ///
    /// For a command that always runs as one role, such as a server that only
    /// humans use.
    pub fn caller_with_role(&self, role: Role) -> Option<Caller> {
        let flags = IdentityFlags {
            role: Some(role),
            ..self.globals.identity.clone().unwrap_or_default()
        };
        // Cannot fail: a flag role skips the variable that can be invalid.
        let caller = resolve(self.tool, &flags, &self.env, true).ok().flatten()?;
        Some(Caller {
            role_reason: RoleReason::Forced,
            ..caller
        })
    }

    /// The directory the process runs in.
    ///
    /// # Errors
    ///
    /// [`CliError::Cwd`] when the system cannot name it, for example because it
    /// was removed.
    pub fn cwd(&self) -> Result<PathBuf, CliError> {
        std::env::current_dir().map_err(CliError::Cwd)
    }
}

/// What the raw arguments say without a successful parse.
struct Scan<'a> {
    json: bool,
    text: bool,
    /// The arguments after the `--` that ends the flags.
    escaped: &'a [OsString],
}

/// Reads `args`, whose first item is the program name, as far as `command`
/// tells which words are values of a flag: such a value is not a flag, also
/// when it is `--text` or `--`.
///
/// Best effort, for a command line that may not parse: it follows subcommands
/// and flags that take one value, and after an unknown or a misplaced word it
/// may take a value for a flag.
fn scan(mut command: clap::Command, args: &[OsString]) -> Scan<'_> {
    // Copies the global flags to every subcommand.
    command.build();
    let mut current = &command;
    let mut scan = Scan {
        json: false,
        text: false,
        escaped: &[],
    };
    let mut words = args.iter().enumerate().skip(1).peekable();
    while let Some((index, word)) = words.next() {
        if word == "--" {
            scan.escaped = &args[index + 1..];
            break;
        }
        scan.json |= word == "--json";
        scan.text |= word == "--text";
        let Some(word) = word.to_str() else {
            continue;
        };
        // The flag whose value is the next word, if `word` leaves one there.
        let open = if let Some(long) = word.strip_prefix("--") {
            current.get_arguments().find(|arg| {
                arg.get_long() == Some(long)
                    || arg
                        .get_all_aliases()
                        .is_some_and(|aliases| aliases.contains(&long))
            })
        } else if let Some(shorts) = word.strip_prefix('-') {
            // In a cluster, the first flag that takes a value takes the rest.
            let mut shorts = shorts.chars();
            shorts
                .find_map(|short| {
                    current.get_arguments().find(|arg| {
                        arg.get_short() == Some(short) && arg.get_action().takes_values()
                    })
                })
                .filter(|_| shorts.as_str().is_empty())
        } else {
            if let Some(subcommand) = current.find_subcommand(word) {
                current = subcommand;
            }
            None
        };
        if let Some(flag) = open
            && flag.get_action().takes_values()
            && !flag.is_require_equals_set()
        {
            words.next_if(|(_, value)| {
                flag.is_allow_hyphen_values_set() || !value.as_encoded_bytes().starts_with(b"-")
            });
        }
    }
    scan
}

/// Writes what `clap` has to say instead of a parsed command, and returns the
/// status to end with.
fn reject(error: &clap::Error, format: Format, env: &Env) -> ExitCode {
    let kind = error.kind();
    if matches!(kind, ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
        // `clap` prints these itself on a terminal, to keep its colour.
        // Elsewhere its own rules would let `CLICOLOR_FORCE` add colour, so
        // the text is written plain. Neither flushes.
        let printed = if env.stdout_tty && !env.no_color() {
            error.print()
        } else {
            write!(io::stdout(), "{}", error.render())
        };
        let printed = printed.and_then(|()| io::stdout().flush());
        return match deliver(printed) {
            Ok(()) => ExitCode::SUCCESS,
            Err(failure) => {
                print_error(&mut io::stderr(), format, &ErrorBody::new(&failure));
                ExitCode::from(Category::Storage.exit())
            }
        };
    }

    let rendered = error.render().to_string();
    // A command group without its subcommand: the message is the group's help,
    // which in text form stands alone.
    if kind == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand && format == Format::Text {
        // There is nowhere to report a failure to write to standard error.
        let _ = io::stderr().write_all(rendered.as_bytes());
    } else {
        let message = rendered.strip_prefix("error: ").unwrap_or(&rendered);
        let body = ErrorBody {
            code: Category::Usage.code(),
            message: message.trim_end_matches('\n').to_owned(),
        };
        print_error(&mut io::stderr(), format, &body);
    }
    ExitCode::from(Category::Usage.exit())
}

/// The arguments of this process, the program name first.
pub fn args_from_process() -> Vec<OsString> {
    std::env::args_os().collect()
}

/// The environment of this process. Every value is kept as the system holds it;
/// a variable whose name is not UTF-8 is left out.
pub fn env_from_process() -> Env {
    Env {
        vars: std::env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
            .collect(),
        stdin_tty: io::stdin().is_terminal(),
        stdout_tty: io::stdout().is_terminal(),
        stderr_tty: io::stderr().is_terminal(),
    }
}

/// Refuses a `<PREFIX>_ROLE`, `_AUTHOR` or `_SESSION` that cannot be used, even
/// when a flag makes the variable unnecessary, so that a mistake in the
/// environment does not hide behind a flag. An empty value is unset. A tool
/// without a human role has no such variables.
fn check_identity_variables(tool: &ToolInfo, env: &Env) -> Result<(), ResolveError> {
    let Some(human) = tool.human_role else {
        return Ok(());
    };
    for suffix in ["ROLE", "AUTHOR", "SESSION"] {
        let variable = format!("{}_{suffix}", tool.env_prefix);
        let Some(value) = env.get_os(&variable) else {
            continue;
        };
        let Some(text) = value.to_str() else {
            return Err(ResolveError::BadValue {
                variable,
                value: value.to_string_lossy().into_owned(),
                expected: "valid UTF-8".to_owned(),
            });
        };
        if suffix == "ROLE" && text != "agent" && text != human {
            return Err(ResolveError::BadValue {
                variable,
                value: text.to_owned(),
                expected: format!("agent or {human}"),
            });
        }
    }
    Ok(())
}
