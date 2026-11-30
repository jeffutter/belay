//! The command tree of cairn v0.3.0, with belay's types and command records.
//!
//! A copy of `cairn/src/cli.rs`: names, clap attributes and help text are
//! cairn's, and only the shared flags, an empty `--project`, the comment body
//! and the `PATH` arguments differ. The inventory test and the `inventory`
//! example both compile this file.

// Neither of the two reads every field.
#![allow(dead_code)]

use belay_cli::{ByteSource, PositionalText, text_name};
use belay_core::{CommandSpec, Specs};
use clap::builder::NonEmptyStringValueParser;
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};

belay_cli::global_args!("CAIRN", human = "reviewer");

text_name!(
    Body,
    "body",
    "BODY",
    "Comment text, or `-` for stdin",
    64 * 1024
);

#[derive(Debug, Parser)]
// A bare `version` would report belay's.
#[command(
    name = "cairn",
    version = "0.3.0",
    about = "Review Artifacts with agents"
)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,

    /// Project root path or name (default: detected from the cwd)
    #[arg(
        long,
        global = true,
        env = "CAIRN_PROJECT",
        value_parser = NonEmptyStringValueParser::new()
    )]
    pub project: Option<String>,

    #[command(subcommand)]
    pub command: Command,
}

/// The whole tree, as `clap` builds it.
pub fn command() -> clap::Command {
    Cli::command()
}

/// The record of every command.
pub fn specs() -> Vec<CommandSpec> {
    Command::specs()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Kind {
    Markdown,
    Html,
    Image,
    Diagram,
    Audio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Mermaid,
    Svg,
}

#[derive(Debug, Subcommand, belay_core::Specs)]
pub enum Command {
    /// Serve the web UI and the untrusted-content port (loopback unless --bind)
    #[belay(local, hidden_from_skill)]
    Serve {
        /// UI port; 0 picks a free port
        #[arg(long, env = "CAIRN_PORT", default_value_t = 7878)]
        port: u16,
        /// Untrusted-content port; 0 picks a free port (default: the UI port + 1,
        /// or a free port when --port is 0)
        #[arg(long, env = "CAIRN_CONTENT_PORT")]
        content_port: Option<u16>,
        /// Address to listen on; 0.0.0.0 exposes the UI to the network, and
        /// then anyone who can reach the ports can read and comment
        #[arg(long, env = "CAIRN_BIND", default_value = "127.0.0.1")]
        bind: std::net::IpAddr,
        /// Host name to put in the URLs the server reports, for browsers on other
        /// machines; needs a non-loopback --bind
        #[arg(long, env = "CAIRN_ADVERTISE_HOST", value_name = "HOST")]
        advertise_host: Option<String>,
        /// Author name the UI posts under (always with role reviewer)
        #[arg(long, env = "CAIRN_REVIEWER", default_value = "reviewer")]
        reviewer_name: String,
    },
    /// Store a new Artifact and print its ref
    #[belay(writes, needs_dir)]
    Submit {
        #[command(flatten)]
        path: ByteSource,
        /// Artifact Kind (inferred from the extension; required for stdin)
        #[arg(long, value_enum)]
        kind: Option<Kind>,
        /// Artifact name (default: the file name; required for stdin)
        #[arg(long)]
        name: Option<String>,
        /// Diagram format (`.mmd` implies mermaid; required for svg and stdin)
        #[arg(long, value_enum)]
        format: Option<Format>,
    },
    /// Replace an Artifact's content with a new Revision and print its ref
    #[belay(writes, needs_dir)]
    Edit {
        /// Artifact id (no `@revision`)
        id: String,
        #[command(flatten)]
        path: ByteSource,
        /// Refuse unless this is still the latest Revision (exit 6)
        #[arg(long)]
        base: Option<i64>,
        /// Replace only this markdown Section ("A > B"); the file must start with its heading
        #[arg(long)]
        section: Option<String>,
        /// Reply "addressed in <ref>" in these Threads (root comment ids, comma-separated); they stay open
        #[arg(long, value_delimiter = ',', value_name = "COMMENT_IDS")]
        addresses: Vec<i64>,
    },
    /// Print an Artifact's content: `abc123` or `abc123@2`
    #[belay(writes, needs_dir)]
    Get {
        /// `abc123` or `abc123@2`; defaults to the latest Revision
        target: String,
        /// Print only this markdown Section ("A > B", children included)
        #[arg(long)]
        section: Option<String>,
        /// Directory to write an image, html or audio Artifact's files into, or a diagram's rendered diagram.svg
        #[arg(long)]
        out: Option<String>,
        /// Print a diagram Artifact as SVG (mermaid is rendered; svg is printed as stored)
        #[arg(long, conflicts_with_all = ["out", "section"])]
        render: bool,
    },
    /// Print the web UI URL of an Artifact (`abc123` or `abc123@2`), on the running server if there is one
    #[belay(reads)]
    View {
        /// `abc123` or `abc123@2`
        target: String,
        /// UI base URL (default: the running server's, else http://127.0.0.1:<CAIRN_PORT or 7878>)
        #[arg(long, env = "CAIRN_URL")]
        url: Option<String>,
    },
    /// Ask the running `cairn serve` for its URL and ports (exit 3 if none is running)
    #[belay(reads)]
    Status,
    /// List a markdown Artifact's headings with their paths and sizes
    #[belay(reads)]
    Outline {
        /// `abc123` or `abc123@2`; defaults to the latest Revision
        target: String,
    },
    /// List a markdown Artifact's `cairn:` embeds, resolved now, with line and alt text
    #[belay(reads)]
    Embeds {
        /// `abc123` or `abc123@2`; defaults to the latest Revision
        target: String,
    },
    /// List Artifacts, newest activity first
    #[belay(reads, needs_dir)]
    List {
        /// Only this Kind
        #[arg(long, value_enum)]
        kind: Option<Kind>,
        /// Only Artifacts created by the caller (its Session if it has one, else its author)
        #[arg(long)]
        mine: bool,
        /// Only Artifacts with open Threads
        #[arg(long)]
        open: bool,
        /// Only Artifacts last updated longer ago than this: 30d, 12h, 90m, 45s, 2w
        #[arg(long, value_name = "DURATION")]
        older_than: Option<String>,
        /// Maximum rows
        #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(i64).range(1..))]
        limit: i64,
        /// Show Artifacts of every Project
        #[arg(long, conflicts_with = "project_root")]
        all_projects: bool,
        /// Also show Artifacts of every linked worktree of the Project
        #[arg(long)]
        all_worktrees: bool,
        /// Only the Project with this root path (narrows a name shared by several)
        #[arg(long, value_name = "PATH")]
        project_root: Option<String>,
    },
    /// Comments and Threads
    Comment {
        #[command(subcommand)]
        action: CommentAction,
    },
    /// Print SKILL.md for agents to stdout (--check <PATH>: exit 1 if an installed copy is stale)
    #[belay(local, needs_dir, hidden_from_skill)]
    Skill {
        /// Compare this installed copy with the current output; exit 0 if current, 1 if stale
        #[arg(long, value_name = "PATH")]
        check: Option<String>,
    },
    /// Delete Artifacts with all their Revisions
    #[belay(writes)]
    Delete {
        /// Artifact ids
        #[arg(required = true, num_args = 1..)]
        ids: Vec<String>,
        /// Confirm the deletion (there is no prompt)
        #[arg(long)]
        yes: bool,
    },
}

/// `a-b` or a single line `a`, 1-based and inclusive.
fn parse_lines(s: &str) -> Result<(i64, i64), String> {
    let bad = || format!("bad line range {s:?}: use a-b or a single line number");
    let num = |t: &str| t.parse::<i64>().ok().filter(|n| *n >= 1).ok_or_else(bad);
    match s.split_once('-') {
        Some((a, b)) => {
            let (a, b) = (num(a)?, num(b)?);
            if b < a {
                return Err(bad());
            }
            Ok((a, b))
        }
        None => num(s).map(|n| (n, n)),
    }
}

#[derive(Debug, Subcommand, belay_core::Specs)]
pub enum CommentAction {
    /// Add a Comment (a new Thread, or a reply with --reply)
    #[belay(writes)]
    Add {
        /// `abc123` or `abc123@2`; defaults to the latest Revision
        target: String,
        #[command(flatten)]
        body: PositionalText<Body>,
        /// Anchor to a line range of a text Artifact (`a-b` or `a`); the quote is stored
        #[arg(long, value_parser = parse_lines, conflicts_with = "reply")]
        lines: Option<(i64, i64)>,
        /// Anchor to a markdown Section ("A > B"), resolved against the Comment's own Revision
        #[arg(long, conflicts_with = "reply")]
        section: Option<String>,
        /// Reply in the Thread of this root Comment id
        #[arg(long, value_name = "COMMENT_ID")]
        reply: Option<i64>,
    },
    /// Resolve a Thread
    #[belay(writes)]
    Resolve {
        /// Root Comment id of the Thread
        thread_id: i64,
    },
    /// Reopen a resolved Thread
    #[belay(writes)]
    Reopen {
        /// Root Comment id of the Thread
        thread_id: i64,
    },
    /// List Threads (open ones by default, on any Revision, stale included)
    #[belay(reads, needs_dir)]
    List {
        /// Only this Artifact (no `@revision`); ignores the Session scope
        target: Option<String>,
        /// Include resolved Threads
        #[arg(long)]
        all: bool,
        /// Only Threads holding a Comment newer than this id, with all their
        /// replies; the open/--all rule still applies
        #[arg(long, value_name = "COMMENT_ID")]
        since: Option<i64>,
        /// Block until something newer than --since (default: the highest
        /// Comment id now) exists; exit 5 on timeout
        #[arg(long)]
        wait: bool,
        /// Seconds to wait before giving up
        #[arg(long, default_value_t = 60, requires = "wait", value_name = "SECS")]
        timeout: u64,
        /// Show Artifacts of every Project
        #[arg(long, conflicts_with = "project_root")]
        all_projects: bool,
        /// Also show Artifacts of every linked worktree of the Project
        #[arg(long)]
        all_worktrees: bool,
        /// Only the Project with this root path (narrows a name shared by several)
        #[arg(long, value_name = "PATH")]
        project_root: Option<String>,
    },
}
