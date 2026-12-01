//! Checks for a tool's own tests.

use clap::error::ErrorKind;

use crate::Skill;

/// Panics unless every command of the tool that the skill's prose shows parses
/// with [`Skill::command`], and there is at least one.
///
/// The prose is [`Skill::template`] and [`Skill::slots`]. A command is a line of
/// a fenced block, or one indented four spaces, whose first word is the tool's
/// name. A line that ends in `\` continues on the next one. A command ends at a
/// pipe, a redirection to a file, `&&`, `;` or a heredoc, written as a word of
/// its own; the lines of a heredoc are not read as commands. `--help` and
/// `--version` count as parsed.
///
/// `clap` reads the environment of the test process, so a variable of the tool
/// that is set there, such as `<PREFIX>_ROLE`, can change a result.
///
/// # Panics
///
/// With the line, for a command with an unbalanced quote or one that does not
/// parse. With the tool's name, when the prose shows no command.
pub fn assert_prose_parses(skill: &Skill<'_>) {
    let texts = std::iter::once(skill.template).chain(skill.slots.iter().map(|(_, text)| *text));
    let mut found = 0;
    for text in texts {
        found += parse_commands(skill, text);
    }
    assert!(
        found > 0,
        "the skill prose shows no `{}` command",
        skill.tool.name
    );
}

/// Parses the commands of one text and returns how many it has. A block never
/// runs from one text into the next.
fn parse_commands(skill: &Skill<'_>, text: &str) -> usize {
    let mut found = 0;
    let mut fenced = false;
    // The line that ends the heredoc being skipped.
    let mut delimiter: Option<String> = None;
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if let Some(end) = &delimiter {
            if line.trim() == end {
                delimiter = None;
            }
            continue;
        }
        if is_fence(line) {
            fenced = !fenced;
            continue;
        }
        if !fenced && !line.starts_with("    ") {
            continue;
        }
        let mut command = line.to_owned();
        while command.ends_with('\\') {
            command.pop();
            match lines.next_if(|next| !is_fence(next)) {
                Some(next) => command.push_str(next),
                None => break,
            }
        }
        if command.split_whitespace().next() != Some(skill.tool.name) {
            continue;
        }
        let command = command.trim();
        let mut words = shlex::split(command)
            .unwrap_or_else(|| panic!("unbalanced quote in the skill command `{command}`"));
        delimiter = heredoc_delimiter(&words);
        if let Some(end) = words.iter().position(|word| ends_command(word)) {
            words.truncate(end);
        }
        if let Err(error) = skill.command.clone().try_get_matches_from(words)
            && !matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            )
        {
            panic!("the skill command `{command}` does not parse: {error}");
        }
        found += 1;
    }
    found
}

fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

/// The delimiter of the first heredoc that `words` open. The words have lost
/// their quotes, and the delimiter may be a word of its own.
fn heredoc_delimiter(words: &[String]) -> Option<String> {
    let mut words = words.iter();
    // `<<<` passes a word as input and opens nothing.
    let rest = words.find_map(|word| {
        word.strip_prefix("<<")
            .filter(|rest| !rest.starts_with('<'))
    })?;
    match rest.strip_prefix('-').unwrap_or(rest) {
        "" => words.next().cloned(),
        delimiter => Some(delimiter.to_owned()),
    }
}

/// Whether the shell, not the command, reads `word` and what follows it.
fn ends_command(word: &str) -> bool {
    word.starts_with("<<") || ["|", ">", ">>", "&&", ";"].contains(&word)
}
