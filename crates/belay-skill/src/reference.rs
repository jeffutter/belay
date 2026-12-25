//! The command reference: the global flags, one section for each command the
//! skill shows, and the exit table.

use std::fmt::Write as _;

use belay_core::{CommandSpec, EXIT_TABLE, Role, RolesAllowed, ToolInfo};
use clap::{Arg, ArgAction, ArgGroup, Command};

use crate::{Error, Skill};

/// The name of the subcommand `clap` generates.
const HELP: &str = "help";

/// The whole reference, as blocks separated by one blank line.
pub(crate) fn build(skill: &Skill<'_>) -> Result<String, Error> {
    let mut root = skill.command.clone();
    // Sets the positional indexes and the value counts, and copies the global
    // arguments to every command.
    root.build();

    let mut blocks = vec![format!(
        "Results and errors are JSON for an agent, and whenever output is not a terminal. \
         `--text` or `{}_FORMAT=text` asks for text.",
        skill.tool.env_prefix
    )];
    let globals = bullets(shown_args(&root).filter(|arg| arg.is_global_set()));
    if let Some(globals) = globals {
        blocks.push("Global flags, accepted by every command:".to_owned());
        blocks.push(globals);
    }
    sections(skill, &root, &mut Vec::new(), &mut blocks)?;
    blocks.push("Exit codes:".to_owned());
    blocks.push(exit_table(skill.advice));
    Ok(blocks.join("\n\n"))
}

/// Appends the sections of the commands below `parent`, depth first. `path`
/// holds the names that lead to `parent`.
fn sections<'a>(
    skill: &Skill<'_>,
    parent: &'a Command,
    path: &mut Vec<&'a str>,
    blocks: &mut Vec<String>,
) -> Result<(), Error> {
    for command in parent.get_subcommands().filter(|c| !c.is_hide_set()) {
        path.push(command.get_name());
        let record = record(&skill.specs, path);
        // A `help` command without a record is the generated one.
        if record.is_some() || command.get_name() != HELP {
            match record {
                Some(record) if record.in_skill => {
                    blocks.push(format!("### `{}`", usage(skill.tool.name, path, command)));
                    blocks.extend(command.get_about().map(ToString::to_string));
                    blocks.extend(restriction(skill.tool, record.roles));
                    blocks.extend(bullets(
                        shown_args(command).filter(|arg| !arg.is_global_set()),
                    ));
                }
                // Hidden from the skill. Its children have their own records.
                Some(_) => {}
                None if command.get_subcommands().all(|c| c.get_name() == HELP) => {
                    return Err(Error::MissingRecord(path.join(" ")));
                }
                // A group has no section of its own.
                None => {}
            }
            sections(skill, command, path, blocks)?;
        }
        path.pop();
    }
    Ok(())
}

/// The sentence for a command that only one role may run.
fn restriction(tool: &ToolInfo, roles: RolesAllowed) -> Option<String> {
    let role = match roles {
        RolesAllowed::Any => return None,
        RolesAllowed::HumanOnly => Role::Human,
        RolesAllowed::AgentOnly => Role::Agent,
    };
    Some(format!("Only the {} role may run this.", role.label(tool)))
}

fn record<'a>(specs: &'a [CommandSpec], path: &[&str]) -> Option<&'a CommandSpec> {
    specs.iter().find(|spec| spec.path == path)
}

/// The arguments the reference may show: not hidden, and not the help and
/// version flags.
fn shown_args(command: &Command) -> impl Iterator<Item = &Arg> {
    command.get_arguments().filter(|arg| {
        !arg.is_hide_set()
            && !matches!(
                arg.get_action(),
                ArgAction::Help | ArgAction::HelpShort | ArgAction::HelpLong | ArgAction::Version
            )
    })
}

/// One list item for each argument, or `None` for no arguments.
fn bullets<'a>(args: impl Iterator<Item = &'a Arg>) -> Option<String> {
    let lines: Vec<String> = args.map(|arg| format!("- {}", describe(arg))).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// One argument as
/// `` `--flag <VALUE>`: help (values: a, b; default x; required; env X) ``.
fn describe(arg: &Arg) -> String {
    let spelled = if arg.is_positional() {
        format!("<{}>", value_names(arg))
    } else {
        spelled(arg)
    };
    let mut line = format!("`{spelled}`");
    if let Some(help) = arg.get_help() {
        let _ = write!(line, ": {help}");
    }

    let mut notes = Vec::new();
    let takes_values = arg.get_action().takes_values();
    if takes_values {
        let values: Vec<String> = arg
            .get_possible_values()
            .iter()
            .filter(|value| !value.is_hide_set())
            .map(|value| value.get_name().to_owned())
            .collect();
        if !values.is_empty() {
            notes.push(format!("values: {}", values.join(", ")));
        }
        let defaults: Vec<_> = arg
            .get_default_values()
            .iter()
            .map(|value| value.to_string_lossy())
            .collect();
        if !defaults.is_empty() {
            notes.push(format!("default {}", defaults.join(", ")));
        }
    }
    if arg.is_required_set() {
        notes.push("required".to_owned());
    }
    if let Some(env) = arg.get_env() {
        notes.push(format!("env {}", env.to_string_lossy()));
    }
    if !notes.is_empty() {
        let _ = write!(line, " ({})", notes.join("; "));
    }
    line
}

/// The names that stand for the values of `arg`, as inside one pair of angle
/// brackets.
fn value_names(arg: &Arg) -> String {
    match arg.get_value_names() {
        Some(names) => names
            .iter()
            .map(|name| name.as_str())
            .collect::<Vec<_>>()
            .join("> <"),
        None => arg.get_id().as_str().to_uppercase(),
    }
}

/// An argument of a built command as `clap` writes it, which covers `=`, every
/// value name, a fixed or open number of values and an optional value: a flag in
/// its long form, else its short one, then its values; a positional in `<>` or
/// `[]`.
fn spelled(arg: &Arg) -> String {
    let spelled = arg.to_string();
    if arg.get_value_names().is_some() {
        return spelled;
    }
    // Without a name, `clap` shows the id as it is.
    let id = arg.get_id().as_str();
    let name = id.to_uppercase();
    spelled
        .replace(&format!("<{id}>"), &format!("<{name}>"))
        .replace(&format!("[{id}]"), &format!("[{name}]"))
}

/// The usage line, written so that a call typed from left to right after it
/// parses: `[OPTIONS]`, the required flags, the required choices between flags,
/// the positionals by index (a flag that can stand in for one in its place,
/// `--` before one that needs it), and the subcommand. `clap`'s own line is not
/// used because it lists an argument group before the positionals that come
/// ahead of it.
fn usage(tool: &str, path: &[&str], command: &Command) -> String {
    let own: Vec<&Arg> = shown_args(command)
        .filter(|arg| !arg.is_global_set())
        .collect();
    let mut positionals: Vec<&Arg> = own.iter().copied().filter(|a| a.is_positional()).collect();
    positionals.sort_by_key(|arg| arg.get_index());

    // The arguments that have a place on the line.
    let mut written: Vec<&Arg> = Vec::new();
    let is_written =
        |written: &[&Arg], arg: &Arg| written.iter().any(|a| a.get_id() == arg.get_id());

    // The positionals in order, each alone or with the group in its place.
    let mut places: Vec<(Option<&ArgGroup>, Vec<&Arg>)> = Vec::new();
    for &positional in &positionals {
        if is_written(&written, positional) {
            continue;
        }
        let (group, members) = match alternatives(command, &own, positional) {
            Some((group, members)) => (Some(group), members),
            None => (None, vec![positional]),
        };
        written.extend(&members);
        places.push((group, members));
    }

    // The required flags, then the required groups of flags alone
    // (`reorder <--before|--after> <ID>`). A flag that takes as many values as
    // follow it goes after the positionals, which it would take otherwise.
    let mut flags = Vec::new();
    let mut open_flags = Vec::new();
    for &arg in &own {
        if arg.is_positional() || !arg.is_required_set() || is_written(&written, arg) {
            continue;
        }
        if is_open(arg) {
            open_flags.push(spelled(arg));
        } else {
            flags.push(spelled(arg));
        }
        written.push(arg);
    }
    for group in command.get_groups().filter(|g| g.is_required_set()) {
        let members: Vec<&Arg> = group
            .get_args()
            .filter_map(|id| own.iter().copied().find(|arg| arg.get_id() == id))
            .collect();
        // A member already on the line satisfies the group.
        if members.is_empty() || members.iter().any(|arg| is_written(&written, arg)) {
            continue;
        }
        let words: Vec<String> = members.iter().map(|&arg| spelled(arg)).collect();
        let group = bracketed(&words.join("|"), true);
        if members.iter().any(|arg| is_open(arg)) {
            open_flags.push(group);
        } else {
            flags.push(group);
        }
        written.extend(members);
    }

    // The place that comes after `--`, if any. No flag can follow it.
    let after_dashes = (0..places.len()).find(|&at| {
        let (_, members) = &places[at];
        members
            .iter()
            .any(|arg| arg.is_last_set() || arg.is_trailing_var_arg_set() && !open_flags.is_empty())
            || {
                // An open flag in the place before would take this value too. `clap`
                // gives a value after `--` to the last positional, and lets it
                // follow a missing one, only for a command that allows that.
                command.is_allow_missing_positional_set()
                    && at > 0
                    && at + 1 == places.len()
                    && places[at - 1]
                        .1
                        .iter()
                        .any(|arg| !arg.is_positional() && is_open(arg))
            }
    });
    let mut typed: Vec<String> = places
        .iter()
        .enumerate()
        .map(|(at, (group, members))| {
            let dashed = after_dashes == Some(at);
            let Some(group) = group else {
                let word = spelled(members[0]);
                return if !dashed {
                    word
                } else if members[0].is_required_set() {
                    format!("-- {word}")
                } else {
                    format!("[-- {}]", word.replace('[', "<").replace(']', ">"))
                };
            };
            let words: Vec<String> = members
                .iter()
                .map(|&arg| {
                    if !arg.is_positional() {
                        return spelled(arg);
                    }
                    let dashes = if dashed { "-- " } else { "" };
                    format!("{dashes}{}{}", value_names(arg), dots(arg))
                })
                .collect();
            let required = group.is_required_set() || members.iter().any(|a| a.is_required_set());
            bracketed(&words.join("|"), required)
        })
        .collect();
    let end_of_flags = after_dashes.unwrap_or(typed.len());
    typed.splice(end_of_flags..end_of_flags, open_flags);

    let mut words = vec![tool.to_owned()];
    words.extend(path.iter().map(|name| (*name).to_owned()));
    let has_options = own
        .iter()
        .any(|arg| !arg.is_positional() && !is_written(&written, arg));
    // A global flag can also follow the command, except where the rest of the
    // line is taken.
    let takes_the_rest =
        after_dashes.is_some() || positionals.iter().any(|arg| arg.is_trailing_var_arg_set());
    if has_options || takes_the_rest && shown_args(command).any(Arg::is_global_set) {
        words.push("[OPTIONS]".to_owned());
    }
    words.extend(flags);
    words.extend(typed);
    let has_subcommands = command
        .get_subcommands()
        .any(|c| !c.is_hide_set() && c.get_name() != HELP);
    if command.is_subcommand_required_set() {
        words.push("<COMMAND>".to_owned());
    } else if has_subcommands {
        words.push("[COMMAND]".to_owned());
    }
    words.join(" ")
}

/// Whether `arg` takes as many values as follow it, up to a limit.
fn is_open(arg: &Arg) -> bool {
    arg.get_num_args()
        .is_some_and(|range| range.max_values() > range.min_values())
}

/// The group that is written in the place of `positional`, with its members of
/// `own` in the group's order: one that lets a flag stand in for it, or a
/// required one that no member fills by being required itself.
///
/// A group that accepts several of its arguments counts only if it is the
/// latter: `clap`'s derive puts all fields of a struct in such a group.
fn alternatives<'a>(
    command: &'a Command,
    own: &[&'a Arg],
    positional: &Arg,
) -> Option<(&'a ArgGroup, Vec<&'a Arg>)> {
    command.get_groups().find_map(|group| {
        // `is_multiple` borrows mutably.
        if !group.get_args().any(|id| id == positional.get_id()) {
            return None;
        }
        let members: Vec<&Arg> = group
            .get_args()
            .filter_map(|id| own.iter().copied().find(|arg| arg.get_id() == id))
            .collect();
        let unfilled = group.is_required_set() && !members.iter().any(|a| a.is_required_set());
        let stands_in =
            !group.clone().is_multiple() && members.iter().any(|arg| !arg.is_positional());
        (unfilled || stands_in).then_some((group, members))
    })
}

fn bracketed(word: &str, required: bool) -> String {
    if required {
        format!("<{word}>")
    } else {
        format!("[{word}]")
    }
}

/// `...` if one call can give `arg` more than one value.
fn dots(arg: &Arg) -> &'static str {
    let repeats = matches!(arg.get_action(), ArgAction::Append)
        || arg
            .get_num_args()
            .is_some_and(|range| range.max_values() > 1);
    if repeats { "..." } else { "" }
}

fn exit_table(advice: &[(u8, &str)]) -> String {
    let mut table = String::from(
        "| Code | Name | Meaning | What to do |\n\
         | --- | --- | --- | --- |",
    );
    for row in EXIT_TABLE.iter() {
        let names: Vec<String> = row.names.iter().map(|name| format!("`{name}`")).collect();
        let advice = advice
            .iter()
            .find(|(code, _)| *code == row.code)
            .map_or(row.advice, |(_, advice)| advice);
        // A line break would end the row, and a bare `|` the cell.
        let advice = advice.trim_end().lines().collect::<Vec<_>>().join(" ");
        let advice = advice.replace("\\|", "|").replace('|', "\\|");
        let _ = write!(
            table,
            "\n| {} | {} | {} | {advice} |",
            row.code,
            names.join(", "),
            row.meaning,
        );
    }
    table
}
