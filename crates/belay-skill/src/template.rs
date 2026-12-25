//! The skill file: its header and the filled template.

use std::fmt::Write as _;

use sha2::{Digest, Sha256};

use crate::reference;
use crate::{Error, Skill};

/// The built-in slot that holds the command reference.
const REFERENCE: &str = "reference";

/// The built-in slot that says how to pass long text.
const INPUT: &str = "input";

/// The text of [`INPUT`]. `{name}` stands for the tool's name.
const INPUT_TEXT: &str = r#"Pass long or Markdown text through standard input with a quoted heredoc, so the shell changes nothing:

    {name} <command> --<field>-file - <<'EOF'
    Text with `backticks`, $(parentheses) and "quotes" arrives as written.
    EOF

Only one argument per call can read standard input. For several long fields, write each to a file and pass its `--<field>-file` flag."#;

/// The complete file: the header, a blank line and the body that the header's
/// hash covers. It ends in exactly one newline.
pub(crate) fn render(skill: &Skill<'_>) -> Result<String, Error> {
    let body = body(skill)?;
    let mut hash = String::new();
    for byte in Sha256::digest(body.as_bytes()) {
        // Writing to a string cannot fail.
        let _ = write!(hash, "{byte:02x}");
    }
    let name = skill.tool.name;
    Ok(format!(
        "---\nname: {name}\ndescription: {}\n{name}_version: {}\nhash: {hash}\n---\n\n{body}",
        skill.description, skill.tool.version,
    ))
}

/// The template with its slots filled, ending in exactly one newline.
fn body(skill: &Skill<'_>) -> Result<String, Error> {
    if skill.description.contains(['\n', '\r']) {
        return Err(Error::Description);
    }
    for &(code, _) in skill.advice {
        let has_row = belay_core::EXIT_TABLE.iter().any(|row| row.code == code);
        if !has_row {
            return Err(Error::UnknownExit(code));
        }
    }
    if let Some((name, _)) = skill
        .slots
        .iter()
        .find(|(name, _)| [REFERENCE, INPUT].contains(name))
    {
        return Err(Error::ReservedSlot((*name).to_owned()));
    }

    for (index, (name, _)) in skill.slots.iter().enumerate() {
        if skill.slots[..index].iter().any(|(other, _)| other == name) {
            return Err(Error::DuplicateSlot((*name).to_owned()));
        }
    }

    let reference = reference::build(skill)?;
    let input = INPUT_TEXT.replace("{name}", skill.tool.name);
    let mut slots = skill.slots.to_vec();
    slots.push((REFERENCE, &reference));
    slots.push((INPUT, &input));
    let mut body = fill(skill.template, &slots)?;
    body.truncate(body.trim_end_matches('\n').len());
    body.push('\n');
    Ok(body)
}

/// Replaces each `{{name}}` of `template` with its slot's value, in one pass, so
/// that braces in a value stay as they are. Every slot must be used.
fn fill(template: &str, slots: &[(&str, &str)]) -> Result<String, Error> {
    let mut filled = String::new();
    let mut used = Vec::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once("{{") {
        let (name, after) = after.split_once("}}").ok_or(Error::UnterminatedSlot)?;
        let (_, value) = slots
            .iter()
            .find(|(slot, _)| *slot == name)
            .ok_or_else(|| Error::UnknownSlot(name.to_owned()))?;
        filled.push_str(before);
        filled.push_str(value.trim_end());
        used.push(name);
        rest = after;
    }
    filled.push_str(rest);
    match slots.iter().find(|(name, _)| !used.contains(name)) {
        Some((name, _)) => Err(Error::UnusedSlot((*name).to_owned())),
        None => Ok(filled),
    }
}
