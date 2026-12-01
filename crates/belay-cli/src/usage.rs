//! Usage lines that list positionals in the order they are typed.
//!
//! `clap` writes a required group before every positional. A text that is a
//! positional or a file flag is such a group, so a positional typed before the
//! text would follow it on the line. `clap` has no setting for this order, so
//! the line of an affected command is written here.

use std::fmt::Write as _;

use clap::{Arg, ArgAction, ArgGroup, Command, builder::Styles};

/// Returns `command` with a usage line in typed order on each command, at any
/// depth, whose line `clap` would write out of order, both in help and in parse
/// errors. Every other command, and one with its own
/// [`override_usage`](Command::override_usage), is left as it is.
///
/// A line written here starts with the `clap` command names, whatever name the
/// program was called by. [`Cli::parse`](crate::Cli::parse) applies this
/// itself.
pub fn usage_in_typed_order(command: Command) -> Command {
    // Positional indexes and inherited arguments exist only after a build, and a
    // command cannot be changed once it is built.
    let mut built = command.clone();
    built.build();
    let path = command.get_name().to_owned();
    apply(command, &built, &path)
}

/// Overrides the lines of `command` and of those below it. `built` is its built
/// twin, and `path` the names that lead to it.
fn apply(command: Command, built: &Command, path: &str) -> Command {
    let command = command.mut_subcommands(|sub| match built.find_subcommand(sub.get_name()) {
        Some(twin) => {
            let path = format!("{path} {}", sub.get_name());
            apply(sub, twin, &path)
        }
        None => sub,
    });
    if command.get_overridden_usage().is_none() && is_misordered(built) {
        command.override_usage(line(built, path))
    } else {
        command
    }
}

/// Whether a required choice between a positional and a flag follows an earlier
/// positional, which `clap` then writes after it.
fn is_misordered(command: &Command) -> bool {
    command.get_groups().any(|group| {
        // `is_multiple` borrows mutably.
        if !group.is_required_set() || group.clone().is_multiple() {
            return false;
        }
        let members = members(command, group);
        let Some(first) = members.iter().filter_map(|arg| arg.get_index()).min() else {
            return false;
        };
        members.iter().any(|arg| !arg.is_positional())
            && command.get_positionals().any(|other| {
                other.get_index() < Some(first) && (other.is_required_set() || !other.is_hide_set())
            })
    })
}

/// The arguments of `group`, those of the groups inside it included.
fn members<'a>(command: &'a Command, group: &ArgGroup) -> Vec<&'a Arg> {
    group
        .get_args()
        .flat_map(
            |id| match command.get_arguments().find(|arg| arg.get_id() == id) {
                Some(arg) => vec![arg],
                None => command
                    .get_groups()
                    .find(|inner| inner.get_id() == id)
                    .map_or_else(Vec::new, |inner| members(command, inner)),
            },
        )
        .collect()
}

/// The usage line of a built command, in `clap`'s shape and styles:
/// `[OPTIONS]`, the required flags, the required choices between flags, then the
/// positionals by index, each choice with a positional in that positional's
/// place, and last the subcommand.
fn line(command: &Command, path: &str) -> String {
    let styles: &Styles = command.get_styles();
    let literal = styles.get_literal();
    let placeholder = styles.get_placeholder();
    let styled_literal = |word: &str| format!("{literal}{word}{literal:#}");
    let styled_placeholder = |word: &str| format!("{placeholder}{word}{placeholder:#}");
    let flag = |arg: &Arg| {
        let spelled = arg.to_string();
        let end = spelled.find([' ', '=', '[']).unwrap_or(spelled.len());
        let (name, value) = spelled.split_at(end);
        format!("{}{}", styled_literal(name), styled_placeholder(value))
    };

    let choices: Vec<Vec<&Arg>> = command
        .get_groups()
        .filter(|group| group.is_required_set())
        .map(|group| members(command, group))
        .collect();
    let choice_of = |arg: &Arg| {
        choices
            .iter()
            .position(|members| members.iter().any(|a| a.get_id() == arg.get_id()))
    };
    let choice = |members: &[&Arg]| {
        let spelled: Vec<String> = members
            .iter()
            .map(|arg| match arg.get_value_names() {
                // A positional stands without its brackets inside a choice.
                Some(names) if arg.is_positional() => names
                    .iter()
                    .map(|name| name.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                _ if arg.is_positional() => arg.get_id().to_string(),
                _ => arg.to_string(),
            })
            .collect();
        styled_placeholder(&format!("<{}>", spelled.join("|")))
    };

    let mut words = vec![styled_literal(path)];

    let has_options = command.get_arguments().any(|arg| {
        !arg.is_positional()
            && !matches!(arg.get_long(), Some("help" | "version"))
            && !matches!(
                arg.get_action(),
                ArgAction::Help | ArgAction::HelpShort | ArgAction::HelpLong | ArgAction::Version
            )
            && !arg.is_hide_set()
            && !arg.is_required_set()
            && choice_of(arg).is_none()
    });
    if has_options {
        words.push(styled_placeholder("[OPTIONS]"));
    }

    words.extend(
        command
            .get_arguments()
            .filter(|arg| !arg.is_positional() && arg.is_required_set())
            .filter(|arg| choice_of(arg).is_none())
            .map(flag),
    );
    words.extend(
        choices
            .iter()
            .filter(|members| !members.iter().any(|arg| arg.is_positional()))
            .map(|members| choice(members)),
    );

    let mut positionals: Vec<&Arg> = command.get_positionals().collect();
    positionals.sort_by_key(|arg| arg.get_index());
    let mut written = Vec::new();
    for arg in positionals {
        match choice_of(arg) {
            Some(index) if written.contains(&index) => {}
            Some(index) => {
                words.push(choice(&choices[index]));
                written.push(index);
            }
            None if arg.is_hide_set() && !arg.is_required_set() => {}
            None => {
                let word = styled_placeholder(&arg.to_string());
                words.push(match (arg.is_last_set(), arg.is_required_set()) {
                    (false, _) => word,
                    (true, true) => format!("{} {word}", styled_literal("--")),
                    (true, false) => {
                        format!("{} {word}{}", styled_literal("[--"), styled_literal("]"))
                    }
                });
            }
        }
    }

    let has_subcommands = command
        .get_subcommands()
        .any(|sub| !sub.is_hide_set() && sub.get_name() != "help");
    let mut line = words.join(" ");
    if has_subcommands || command.is_allow_external_subcommands_set() {
        let name = command.get_subcommand_value_name().unwrap_or("COMMAND");
        let apart = command.is_subcommand_negates_reqs_set()
            || command.is_args_conflicts_with_subcommands_set();
        let slot = if apart || command.is_subcommand_required_set() {
            format!("<{name}>")
        } else {
            format!("[{name}]")
        };
        // A subcommand that takes the place of the arguments has its own line.
        let before = if apart {
            format!("\n       {} ", styled_literal(path))
        } else {
            " ".to_owned()
        };
        let _ = write!(line, "{before}{}", styled_placeholder(&slot));
    }
    line
}
