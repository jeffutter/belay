//! The command reference: the global flags, one section for each command the
//! skill shows, and the exit table.

use std::fmt::Write as _;

use belay_core::{CommandSpec, EXIT_TABLE};
use clap::{Arg, ArgAction, ArgGroup, Command};

use crate::{Error, Skill};

/// The exit status that is never assigned, which the table leaves out.
pub(crate) const RETIRED_EXIT: u8 = 6;

/// The name of the subcommand `clap` generates.
const HELP: &str = "help";

/// The whole reference, as blocks separated by one blank line.
pub(crate) fn build(skill: &Skill<'_>) -> Result<String, Error> {
    let mut root = skill.command.clone();
    // Sets the positional indexes and the value counts, and copies the global
    // arguments to every command.
    root.build();

    let mut blocks = Vec::new();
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
        format!("<{}>", value_name(arg))
    } else {
        flag(arg)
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

/// The name that stands for the value of `arg`.
fn value_name(arg: &Arg) -> String {
    arg.get_value_names()
        .and_then(|names| names.first())
        .map_or_else(|| arg.get_id().as_str().to_uppercase(), ToString::to_string)
}

/// A flag as typed: its long form, else its short one, then its value.
fn flag(arg: &Arg) -> String {
    let mut spelled = match (arg.get_long(), arg.get_short()) {
        (Some(long), _) => format!("--{long}"),
        (None, Some(short)) => format!("-{short}"),
        // An argument with neither is a positional.
        (None, None) => unreachable!("a flag has a long or a short form"),
    };
    if arg.get_action().takes_values() {
        let _ = write!(spelled, " <{}>", value_name(arg));
    }
    spelled
}

/// The usage line: the command, its positionals in the order they are typed,
/// then what else may follow. `clap`'s own line is not used because it lists an
/// argument group before the positionals that come ahead of it.
fn usage(tool: &str, path: &[&str], command: &Command) -> String {
    let own: Vec<&Arg> = shown_args(command)
        .filter(|arg| !arg.is_global_set())
        .collect();
    let mut positionals: Vec<&Arg> = own.iter().copied().filter(|a| a.is_positional()).collect();
    positionals.sort_by_key(|arg| arg.get_index());

    let mut words = vec![tool.to_owned()];
    words.extend(path.iter().map(|name| (*name).to_owned()));
    // The arguments that a group has already put on the line.
    let mut written: Vec<&Arg> = Vec::new();
    for positional in positionals {
        if written.iter().any(|a| a.get_id() == positional.get_id()) {
            continue;
        }
        let Some((group, members)) = alternatives(command, &own, positional) else {
            let name = bracketed(&value_name(positional), positional.is_required_set());
            words.push(format!("{name}{}", dots(positional)));
            continue;
        };
        let spelled: Vec<String> = members
            .iter()
            .map(|&arg| {
                if arg.is_positional() {
                    format!("{}{}", value_name(arg), dots(arg))
                } else {
                    flag(arg)
                }
            })
            .collect();
        let required = group.is_required_set() || members.iter().any(|a| a.is_required_set());
        words.push(bracketed(&spelled.join("|"), required));
        written.extend(members);
    }

    // A required group of flags alone (`reorder <ID> <--before|--after>`): one
    // of them must be given, so say so instead of hiding them in `[OPTIONS]`.
    for group in command.get_groups() {
        // `is_multiple` borrows mutably.
        if group.clone().is_multiple() || !group.is_required_set() {
            continue;
        }
        let members: Vec<&Arg> = group
            .get_args()
            .filter_map(|id| own.iter().copied().find(|arg| arg.get_id() == id))
            .collect();
        if members.len() < 2
            || members.iter().any(|arg| arg.is_positional())
            || members
                .iter()
                .any(|m| written.iter().any(|a| a.get_id() == m.get_id()))
        {
            continue;
        }
        let spelled: Vec<String> = members.iter().map(|&arg| flag(arg)).collect();
        words.push(bracketed(&spelled.join("|"), true));
        written.extend(members);
    }

    let has_options = own
        .iter()
        .any(|arg| !arg.is_positional() && !written.iter().any(|a| a.get_id() == arg.get_id()));
    if has_options {
        words.push("[OPTIONS]".to_owned());
    }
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

/// The group that lets a flag stand in for `positional`, with its members of
/// `own` in the group's order.
///
/// Only a group that accepts one of its arguments counts: `clap`'s derive also
/// puts all fields of a struct in a group that accepts several.
fn alternatives<'a>(
    command: &'a Command,
    own: &[&'a Arg],
    positional: &Arg,
) -> Option<(&'a ArgGroup, Vec<&'a Arg>)> {
    command.get_groups().find_map(|group| {
        // `is_multiple` borrows mutably.
        if group.clone().is_multiple() || !group.get_args().any(|id| id == positional.get_id()) {
            return None;
        }
        let members: Vec<&Arg> = group
            .get_args()
            .filter_map(|id| own.iter().copied().find(|arg| arg.get_id() == id))
            .collect();
        members
            .iter()
            .any(|arg| !arg.is_positional())
            .then_some((group, members))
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
    for row in EXIT_TABLE.iter().filter(|row| row.code != RETIRED_EXIT) {
        let names: Vec<String> = row.names.iter().map(|name| format!("`{name}`")).collect();
        let advice = advice
            .iter()
            .find(|(code, _)| *code == row.code)
            .map_or(row.advice, |(_, advice)| advice);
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
