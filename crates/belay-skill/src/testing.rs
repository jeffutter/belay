//! Checks for a tool's own tests.

use clap::error::{ContextKind, ContextValue, Error as ClapError, ErrorKind};

use crate::Skill;

/// Panics unless every command of the tool that the skill's prose shows parses
/// with [`Skill::command`], and there is at least one.
///
/// The prose is [`Skill::template`] and [`Skill::slots`]. Commands are read in
/// fenced blocks and in lines indented by four spaces or a tab, as a shell
/// would split them. A line that ends in `\` continues on the next one of its
/// block, and so does a quote that opens a word, up to the line that closes it.
/// `|`, `;`, `&`, `(` and `)` separate commands, a redirection is left out, and
/// the lines of a here document, whichever program reads it, are not commands.
/// A command of the tool is one whose first word is the tool's name, after a
/// `$` prompt, variable assignments and words such as `if` and `!`. `--help`
/// and `--version` count as parsed.
///
/// # What is not checked
///
/// * A command inside `$(...)` or backticks, or run by another program, such as
///   `xargs` or `env`.
/// * A value that only the shell or the reader knows. For `<ID>` and `"$ID"`,
///   which stand for one word, the value is not judged. For `$IDS`, `*`,
///   `[OPTIONS]`, `...` and the like, which can stand for any number of words,
///   only an unknown subcommand or flag that is written out fails.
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
    let lines: Vec<&str> = text.lines().collect();
    let mut found = 0;
    let mut fenced = false;
    let mut next = 0;
    while let Some(&line) = lines.get(next) {
        next += 1;
        if is_fence(line) {
            fenced = !fenced;
            continue;
        }
        if !fenced && !is_indented(line) {
            continue;
        }
        // The lines that may continue this one are those of its block.
        let in_block = |more: &&&str| {
            !is_fence(more) && (fenced || more.trim().is_empty() || is_indented(more))
        };
        let mut command = line.to_owned();
        let mut end = next;
        let script = loop {
            let script = read(&command);
            let continued = command.ends_with('\\');
            let open = matches!(script, Err(at) if starts_a_word(&command[..at]));
            match lines.get(end).filter(in_block) {
                Some(more) if continued || open => {
                    if continued {
                        command.pop();
                    } else {
                        command.push('\n');
                    }
                    command.push_str(more);
                    end += 1;
                }
                _ => break script,
            }
        };
        match script {
            Ok(_) => next = end,
            // Nothing closed the quote, so the lines after it are read again.
            Err(_) => command = line.to_owned(),
        }
        let command = command.trim();
        let Ok(script) = script else {
            let first = command
                .split_whitespace()
                .find(|word| !precedes_a_command(word));
            assert!(
                first != Some(skill.tool.name),
                "unbalanced quote in the skill command `{command}`"
            );
            continue;
        };
        for words in &script.commands {
            let start = words
                .iter()
                .position(|word| !precedes_a_command(&word.text));
            let words = &words[start.unwrap_or(words.len())..];
            if words
                .first()
                .is_none_or(|word| word.text != skill.tool.name)
            {
                continue;
            }
            let args = words.iter().map(|word| &word.text);
            if let Err(error) = skill.command.clone().try_get_matches_from(args)
                && !matches!(
                    error.kind(),
                    ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
                )
                && !excused(&error, words)
            {
                panic!("the skill command `{command}` does not parse: {error}");
            }
            found += 1;
        }
        // The lines of each here document, if it ends.
        for delimiter in &script.heredocs {
            if let Some(length) = lines[next..].iter().position(|l| l.trim() == delimiter) {
                next += length + 1;
            }
        }
    }
    found
}

fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

fn is_indented(line: &str) -> bool {
    line.starts_with("    ") || line.starts_with('\t')
}

/// Whether a quote that follows `before` opens a word, as the one in `'a b'`
/// does and the apostrophe in `don't` does not.
fn starts_a_word(before: &str) -> bool {
    before.is_empty() || before.ends_with(|c: char| c.is_whitespace() || "=(|;&".contains(c))
}

/// Whether the shell reads `word`, when it comes first, ahead of the program's
/// name: a prompt, a keyword or a variable assignment.
fn precedes_a_command(word: &str) -> bool {
    const WORDS: [&str; 11] = [
        "$", "if", "then", "else", "elif", "while", "until", "do", "!", "{", "time",
    ];
    WORDS.contains(&word)
        || word.split_once('=').is_some_and(|(name, _)| {
            name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// What the check knows of a word, from most to least.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Known {
    /// As written.
    #[default]
    Text,
    /// One word, with a value that is not written.
    Count,
    /// Any number of words.
    Nothing,
}

struct Word {
    /// Without quotes, if the shell would leave one word.
    text: String,
    known: Known,
}

impl Word {
    fn new(raw: String, known: Known) -> Self {
        // `...` stands for the words that are left out.
        let known = if raw.ends_with("...") {
            Known::Nothing
        } else {
            known
        };
        // `shlex` cannot split an expansion that holds spaces, which stays as
        // written.
        let text = match shlex::split(&raw) {
            Some(mut words) if words.len() == 1 => words.remove(0),
            _ => raw,
        };
        Self { text, known }
    }
}

/// A logical line as the shell splits it.
struct Script {
    commands: Vec<Vec<Word>>,
    /// The delimiter of each here document the line opens.
    heredocs: Vec<String>,
}

/// Splits a logical line, or gives the position of a quote or substitution in
/// it that is left open. This reads as much of the shell's grammar as the
/// examples of a skill need: each of `|;&()` starts another command, and the
/// word after a redirection is not an argument.
fn read(line: &str) -> Result<Script, usize> {
    let mut script = Script {
        commands: vec![Vec::new()],
        heredocs: Vec::new(),
    };
    // The word being read, as written.
    let (mut raw, mut known) = (String::new(), Known::Text);
    // The redirection whose target that word is.
    let mut redirection = None;
    let mut at = 0;
    loop {
        let rest = &line[at..];
        let next = rest.chars().next();
        let after = &rest[next.map_or(0, char::len_utf8)..];
        // The length of what `rest` adds to the word, or `None` if it ends it.
        let piece = match next {
            None => None,
            Some('\\') => Some((
                1 + after.chars().next().map_or(0, char::len_utf8),
                Known::Text,
            )),
            Some(quote @ ('\'' | '"')) => {
                let end = match quote {
                    '"' => closing_quote(after),
                    _ => after.find(quote),
                }
                .ok_or(at)?;
                let inside = &after[..end];
                let unwritten =
                    holds_placeholder(inside) || quote == '"' && inside.contains(['$', '`']);
                let of_quote = if unwritten { Known::Count } else { Known::Text };
                Some((end + 2, of_quote))
            }
            Some('`') => Some((after.find('`').ok_or(at)? + 2, Known::Nothing)),
            Some('$') if after.starts_with('(') => {
                Some((1 + balanced(after, '(', ')').ok_or(at)?, Known::Nothing))
            }
            Some('$')
                if after.starts_with(|c: char| c.is_ascii_alphanumeric() || "_{@*".contains(c)) =>
            {
                Some((1, Known::Nothing))
            }
            Some('*' | '?' | '[') => Some((1, Known::Nothing)),
            Some('<') => placeholder(rest).map(|length| {
                let one = !rest[..length].contains(['|', ' ']);
                (length, if one { Known::Count } else { Known::Nothing })
            }),
            Some('>' | '|' | ';' | '&' | '(' | ')') => None,
            Some('#') if raw.is_empty() => return Ok(script),
            Some(c) => (!c.is_whitespace()).then(|| (c.len_utf8(), Known::Text)),
        };
        if let Some((length, of_piece)) = piece {
            raw.push_str(&rest[..length]);
            known = known.max(of_piece);
            at += length;
            continue;
        }

        let mut length = rest.len() - rest.trim_start_matches(['<', '>', '|', ';', '&']).len();
        let operator = &rest[..length];
        let redirects = operator.contains(['<', '>']);
        // Digits that touch a redirection name a file descriptor.
        if redirects && raw.chars().all(|c| c.is_ascii_digit()) {
            raw.clear();
        }
        if !raw.is_empty() {
            let word = Word::new(std::mem::take(&mut raw), known);
            known = Known::Text;
            match redirection.take() {
                Some("<<") => script.heredocs.push(word.text),
                Some(_) => {}
                None => script.commands.last_mut().expect("never empty").push(word),
            }
        }
        let Some(c) = next else {
            return Ok(script);
        };
        if redirects {
            redirection = Some(operator);
            // `<<-` strips the tabs ahead of the delimiter.
            if operator == "<<" && rest[length..].starts_with('-') {
                length += 1;
            }
        } else if length > 0 || matches!(c, '(' | ')') {
            redirection = None;
            script.commands.push(Vec::new());
        }
        at += length.max(c.len_utf8());
    }
}

/// The position of the `"` that closes a string that `text` is the inside of.
fn closing_quote(text: &str) -> Option<usize> {
    let mut escaped = false;
    text.char_indices()
        .find(|&(_, c)| {
            let closes = c == '"' && !escaped;
            escaped = c == '\\' && !escaped;
            closes
        })
        .map(|(at, _)| at)
}

/// The length of the bracketed text that starts `text`.
fn balanced(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0;
    for (at, c) in text.char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(at + c.len_utf8());
            }
        }
    }
    None
}

/// The length of the placeholder, such as `<ID>` or `<NAME|--file <PATH>>`,
/// that starts `text`, if it is one and not a redirection from a file.
fn placeholder(text: &str) -> Option<usize> {
    let length = balanced(text, '<', '>')?;
    let inside = &text[1..length - 1];
    let named = inside.starts_with(|c: char| c.is_alphabetic() || c == '-');
    let spaced = inside.contains(char::is_whitespace) && !inside.contains(['|', '<']);
    let ends = text[length..]
        .chars()
        .next()
        .is_none_or(|c| c.is_whitespace() || ".,:;/-|&)".contains(c));
    (named && !spaced && ends).then_some(length)
}

/// Whether the inside of a quoted word has a placeholder, as `"<ID>"` does.
fn holds_placeholder(text: &str) -> bool {
    text.match_indices('<')
        .any(|(at, _)| placeholder(&text[at..]).is_some())
}

/// Whether `error` may come from what the check does not know of `words`.
fn excused(error: &ClapError, words: &[Word]) -> bool {
    let context = |kind| match error.get(kind) {
        Some(ContextValue::String(text)) => Some(text.as_str()),
        _ => None,
    };
    // Whether the text clap complains about is one that is not written.
    let unwritten = |kind| {
        context(kind).is_some_and(|text| {
            !text.is_empty()
                && words
                    .iter()
                    .any(|word| word.known > Known::Text && word.text.contains(text))
        })
    };
    let bad_value = matches!(
        error.kind(),
        ErrorKind::InvalidValue | ErrorKind::ValueValidation
    );
    match words
        .iter()
        .map(|word| word.known)
        .max()
        .unwrap_or_default()
    {
        Known::Text => false,
        Known::Count => bad_value && unwritten(ContextKind::InvalidValue),
        Known::Nothing => match error.kind() {
            ErrorKind::InvalidSubcommand => unwritten(ContextKind::InvalidSubcommand),
            ErrorKind::UnknownArgument => {
                unwritten(ContextKind::InvalidArg)
                    || !context(ContextKind::InvalidArg).is_some_and(|a| a.starts_with('-'))
            }
            _ => true,
        },
    }
}
