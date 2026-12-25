//! The `schema` and `docs` commands of a tool that documents its contracts.
//!
//! Some contracts are too large or too precise for a skill: the shape of an
//! input file, the JSON a command prints, the rules of an authoring format. A
//! tool registers them once in a [`Contract`] and gives its command line two
//! commands, `schema [NAME]` and `docs [TOPIC]`, whose handlers call
//! [`Contract::schema_reply`] and [`Contract::docs_reply`]. The skill
//! reference lists those commands like any other, so an agent is told to read
//! them.

use std::borrow::Cow;

use belay_core::{Categorize, Category, Render, Style};
use serde::Serialize;
use serde_json::Value;
use thiserror::Error;

/// One registered name: what it is called, a line about it, and its body.
#[derive(Debug, Clone)]
struct Entry<T> {
    name: String,
    summary: String,
    body: T,
}

/// The named schemas and doc topics of a tool.
///
/// A schema is a JSON value or text. belay does not derive it; the tool derives
/// a JSON schema from the types its commands parse and print (for example with
/// `schemars`), so it cannot drift from them. A schema that is not JSON, such
/// as a TypeScript declaration file or a grammar, is registered as text and
/// printed as it was registered. Doc text may be built at run time.
#[derive(Debug, Clone, Default)]
pub struct Contract {
    schemas: Vec<Entry<SchemaBody>>,
    docs: Vec<Entry<Cow<'static, str>>>,
}

/// What a schema is made of.
#[derive(Debug, Clone)]
enum SchemaBody {
    Json(Value),
    Text(Cow<'static, str>),
}

impl Contract {
    /// A contract with nothing registered.
    pub fn new() -> Contract {
        Contract::default()
    }

    /// Registers the schema `name`, described by one line in the index.
    ///
    /// # Panics
    ///
    /// When `name` is empty, has whitespace, or is registered already. These
    /// are mistakes of the tool, not of its caller.
    #[must_use]
    pub fn schema(self, name: &str, summary: &str, schema: Value) -> Contract {
        self.push_schema(name, summary, SchemaBody::Json(schema))
    }

    /// Registers the schema `name` as text, such as a `.d.ts` file or a
    /// grammar. `schema NAME` prints it in both output formats as it was
    /// registered, adding a final newline if it has none.
    ///
    /// # Panics
    ///
    /// As [`Contract::schema`] does; a text schema and a JSON schema cannot
    /// share a name.
    #[must_use]
    pub fn schema_text(
        self,
        name: &str,
        summary: &str,
        text: impl Into<Cow<'static, str>>,
    ) -> Contract {
        self.push_schema(name, summary, SchemaBody::Text(text.into()))
    }

    fn push_schema(mut self, name: &str, summary: &str, body: SchemaBody) -> Contract {
        check_name("schema", name, self.schemas.iter().map(|e| e.name.as_str()));
        self.schemas.push(Entry {
            name: name.to_owned(),
            summary: summary.to_owned(),
            body,
        });
        self
    }

    /// Registers the doc topic `topic`, described by one line in the index.
    ///
    /// # Panics
    ///
    /// As [`Contract::schema`] does.
    #[must_use]
    pub fn doc(
        mut self,
        topic: &str,
        summary: &str,
        text: impl Into<Cow<'static, str>>,
    ) -> Contract {
        check_name(
            "doc topic",
            topic,
            self.docs.iter().map(|e| e.name.as_str()),
        );
        self.docs.push(Entry {
            name: topic.to_owned(),
            summary: summary.to_owned(),
            body: text.into(),
        });
        self
    }

    /// The result of `schema [NAME]`: a JSON schema as pretty JSON, a text
    /// schema, or with no name the index of schemas.
    pub fn schema_reply(&self, name: Option<&str>) -> Result<ContractReply, ContractError> {
        match name {
            None => Ok(index(&self.schemas)),
            Some(name) => {
                let entry = find("schema", &self.schemas, name)?;
                Ok(ContractReply::Body(match &entry.body {
                    SchemaBody::Json(value) => with_newline(
                        serde_json::to_string_pretty(value)
                            .expect("a JSON value always serializes"),
                    ),
                    SchemaBody::Text(text) => with_newline(text.to_string()),
                }))
            }
        }
    }

    /// The result of `docs [TOPIC]`: the prose of the topic, or with no topic
    /// the index of topics.
    pub fn docs_reply(&self, topic: Option<&str>) -> Result<ContractReply, ContractError> {
        match topic {
            None => Ok(index(&self.docs)),
            Some(topic) => {
                let entry = find("doc topic", &self.docs, topic)?;
                Ok(ContractReply::Body(with_newline(entry.body.to_string())))
            }
        }
    }
}

/// Ends `text` with a newline, adding one only when it is missing.
fn with_newline(mut text: String) -> String {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn check_name<'a>(kind: &str, name: &str, mut existing: impl Iterator<Item = &'a str>) {
    assert!(!name.is_empty(), "a {kind} needs a name");
    assert!(
        !name.chars().any(char::is_whitespace),
        "the {kind} name {name:?} has whitespace"
    );
    assert!(
        !existing.any(|other| other == name),
        "the {kind} {name:?} is registered twice"
    );
}

fn index<T>(entries: &[Entry<T>]) -> ContractReply {
    ContractReply::Index(
        entries
            .iter()
            .map(|entry| IndexEntry {
                name: entry.name.clone(),
                summary: entry.summary.clone(),
            })
            .collect(),
    )
}

fn find<'a, T>(
    kind: &'static str,
    entries: &'a [Entry<T>],
    name: &str,
) -> Result<&'a Entry<T>, ContractError> {
    entries
        .iter()
        .find(|entry| entry.name == name)
        .ok_or_else(|| ContractError::Unknown {
            kind,
            name: name.to_owned(),
            valid: entries
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        })
}

/// One line of an index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IndexEntry {
    /// What to pass to the command.
    pub name: String,
    /// One line about it.
    pub summary: String,
}

/// What `schema` and `docs` print.
///
/// A body, JSON or text, is written the same in both output formats, with a
/// final newline added if it has none, so it can
/// be redirected into a file. An index is a JSON array of `{name, summary}` in the JSON
/// format and in the text format one line each: the name, padded to the longest
/// name, two spaces and the summary.
///
/// Closed: the reply is an index or a body, and `Render` matches both.
#[derive(Debug, Clone, PartialEq, Eq, belay_core::Report)]
#[report(done)]
pub enum ContractReply {
    /// The names a command accepts.
    Index(Vec<IndexEntry>),
    /// The schema or prose that was asked for.
    Body(String),
}

impl Render for ContractReply {
    fn json(&self) -> serde_json::Result<String> {
        match self {
            ContractReply::Index(entries) => serde_json::to_string(entries),
            ContractReply::Body(text) => serde_json::to_string(text),
        }
    }

    fn text(&self, _: &Style) -> String {
        match self {
            ContractReply::Index(entries) => {
                let width = entries.iter().map(|e| e.name.len()).max().unwrap_or(0);
                entries
                    .iter()
                    .map(|e| format!("{:width$}  {}", e.name, e.summary))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            ContractReply::Body(text) => text.clone(),
        }
    }

    fn raw(&self) -> Option<&[u8]> {
        match self {
            ContractReply::Index(_) => None,
            ContractReply::Body(text) => Some(text.as_bytes()),
        }
    }
}

/// A name that is not registered.
///
/// Matching on one needs a wildcard arm, because causes may be added.
#[derive(Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContractError {
    /// The message lists the valid names, so a caller can correct itself.
    #[error("unknown {kind} `{name}`; valid: {valid}")]
    Unknown {
        /// `schema` or `doc topic`.
        kind: &'static str,
        /// What the caller asked for.
        name: String,
        /// The registered names, comma separated.
        valid: String,
    },
}

impl Categorize for ContractError {
    fn category(&self) -> Category {
        Category::Usage
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn contract() -> Contract {
        Contract::new()
            .schema("note", "A note", json!({"type": "object"}))
            .schema("list", "Many notes", json!({"type": "array"}))
            .schema_text("scene", "Scene types", "declare const x: number;")
            .doc("names", "Note names", "Names are short.")
    }

    #[test]
    fn no_name_prints_the_index() {
        let reply = contract().schema_reply(None).unwrap();
        assert_eq!(
            reply.json().unwrap(),
            r#"[{"name":"note","summary":"A note"},{"name":"list","summary":"Many notes"},{"name":"scene","summary":"Scene types"}]"#
        );
        assert_eq!(
            reply.text(&Style { color: false }),
            "note   A note\nlist   Many notes\nscene  Scene types"
        );
        assert_eq!(reply.raw(), None);
    }

    #[test]
    fn a_hit_is_raw_in_both_formats() {
        let reply = contract().schema_reply(Some("note")).unwrap();
        assert_eq!(
            reply.raw(),
            Some("{\n  \"type\": \"object\"\n}\n".as_bytes())
        );
        let docs = contract().docs_reply(Some("names")).unwrap();
        assert_eq!(docs.raw(), Some("Names are short.\n".as_bytes()));
    }

    #[test]
    fn a_text_schema_is_written_unchanged() {
        let reply = contract().schema_reply(Some("scene")).unwrap();
        assert_eq!(reply.raw(), Some("declare const x: number;\n".as_bytes()));
    }

    #[test]
    fn a_doc_can_be_built_at_run_time() {
        let text = format!("{} rules", 3);
        let reply = Contract::new()
            .doc("rules", "Rules", text)
            .docs_reply(Some("rules"))
            .unwrap();
        assert_eq!(reply.raw(), Some("3 rules\n".as_bytes()));
    }

    #[test]
    #[should_panic(expected = "registered twice")]
    fn a_text_schema_cannot_reuse_a_json_name() {
        let _ = contract().schema_text("note", "Again", "x");
    }

    #[test]
    fn an_unknown_name_is_a_usage_error_that_lists_the_valid_names() {
        let error = contract().schema_reply(Some("nope")).unwrap_err();
        assert_eq!(error.category(), Category::Usage);
        assert_eq!(
            error.to_string(),
            "unknown schema `nope`; valid: note, list, scene"
        );
        let error = contract().docs_reply(Some("nope")).unwrap_err();
        assert!(error.to_string().contains("valid: names"));
    }

    #[test]
    #[should_panic(expected = "registered twice")]
    fn a_duplicate_name_is_rejected() {
        let _ = contract().schema("note", "Again", json!({}));
    }

    #[test]
    #[should_panic(expected = "needs a name")]
    fn an_empty_name_is_rejected() {
        let _ = Contract::new().doc("", "Nothing", "x");
    }
}
