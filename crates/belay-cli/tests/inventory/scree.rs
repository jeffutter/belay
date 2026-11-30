//! The command tree of scree v0.7.0, with belay's types and command records.
//!
//! A copy of `scree/src/cli.rs`: names, clap attributes and help text are
//! scree's, and only the shared flags and the long text arguments differ. The
//! inventory test and the `inventory` example both compile this file.

// Neither of the two reads every field.
#![allow(dead_code)]

use std::path::PathBuf;

use belay_cli::{
    MIB, OptionalPositionalText, PositionalText, RepeatedText, TextArg, TitleFlag, TitlePositional,
    text_name,
};
use belay_core::{CommandSpec, Specs};
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};

belay_cli::global_args!("SCREE", human = "human");

text_name!(
    Title,
    "title",
    "TITLE",
    "Ticket title, or `-` for stdin (an empty read is an error)",
    MIB
);
text_name!(
    Description,
    "description",
    "DESCRIPTION",
    "Description text, or `-` for stdin (an empty read is an error)",
    MIB
);
text_name!(
    Plan,
    "plan",
    "PLAN",
    "Plan text, or `-` for stdin (an empty read is an error)",
    MIB
);
// Two markers share the name `criterion`: scree shows `--criterion <CRITERIA>`
// on `add`, and `<CRITERION>` on `criteria add`.
text_name!(
    AddCriterion,
    "criterion",
    "CRITERIA",
    "An acceptance criterion, or `-` for stdin; repeatable. A criterion verifies finished work; \
     an open question belongs in `decision add`, not in a \"decide X\" criterion",
    MIB
);
text_name!(
    Criterion,
    "criterion",
    "CRITERION",
    "An acceptance criterion",
    MIB
);
// Not named `Option`, which would hide the standard type.
text_name!(
    OptionText,
    "option",
    "TEXT",
    "A possible answer (repeatable)",
    MIB
);
text_name!(
    Handoff,
    "handoff",
    "HANDOFF",
    "Handoff note for the next worker (done, tried, next), or - for stdin; replaces any earlier one",
    MIB
);
text_name!(
    Evidence,
    "evidence",
    "EVIDENCE",
    "Evidence text, or `-` for stdin (an empty read is an error)",
    MIB
);
text_name!(Rationale, "rationale", "RATIONALE", "Why this answer", MIB);
text_name!(Answer, "answer", "TEXT", "The answer", MIB);
text_name!(Reason, "reason", "REASON", "Why it is abandoned", MIB);
text_name!(Question, "question", "QUESTION", "The question", MIB);
text_name!(Body, "body", "BODY", "The comment", MIB);

#[derive(Debug, Parser)]
// A bare `version` would report belay's.
#[command(name = "scree", version = "0.7.0", about = "Local ticket tracker")]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,

    /// Project for writes made outside a repo
    #[arg(long, global = true, env = "SCREE_PROJECT")]
    pub project: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

/// The whole tree, as `clap` builds it.
pub fn command() -> clap::Command {
    Cli::command()
}

/// The record of every command.
pub fn specs() -> Vec<CommandSpec> {
    Command::specs()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ForWho {
    Agent,
    Human,
}

/// The life of a Ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Status {
    Draft,
    Ready,
    Active,
    Done,
    Abandoned,
}

/// The statuses a new ticket may start in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum NewStatus {
    Draft,
    Ready,
}

#[derive(Debug, Args)]
pub struct AddArgs {
    #[command(flatten)]
    pub title: TitlePositional<Title>,
    /// Make this a subtask of the given top-level ticket
    #[arg(long)]
    pub parent: Option<String>,
    #[command(flatten)]
    pub description: TextArg<Description>,
    #[command(flatten)]
    pub plan: TextArg<Plan>,
    #[command(flatten)]
    pub criteria: RepeatedText<AddCriterion>,
    #[arg(long = "for", value_enum, default_value_t = ForWho::Agent)]
    pub for_who: ForWho,
    #[arg(long, value_enum, default_value_t = NewStatus::Draft)]
    pub status: NewStatus,
    /// A ticket that must be done first; repeatable
    #[arg(long = "blocked-by")]
    pub blocked_by: Vec<String>,
    /// Key for a Project seen for the first time
    #[arg(long)]
    pub key: Option<String>,
}

/// Which tickets a read command looks at; defaults to the current Worktree.
#[derive(Debug, Args, Default)]
pub struct ScopeArgs {
    /// Every Worktree of the Project
    #[arg(long, conflicts_with_all = ["all_projects", "project_root"])]
    pub all_worktrees: bool,
    /// Every Project
    #[arg(long, conflicts_with_all = ["all_worktrees", "project_root"])]
    pub all_projects: bool,
    /// Narrow to the Project at this root
    #[arg(long, conflicts_with_all = ["all_worktrees", "all_projects"])]
    pub project_root: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct NextArgs {
    /// Whose tickets to pick from; defaults to the caller's Role
    #[arg(long = "for", value_enum)]
    pub for_who: Option<ForWho>,
    /// Default 1
    #[arg(long)]
    pub limit: Option<u32>,
    #[command(flatten)]
    pub scope: ScopeArgs,
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Tickets to write, each with its subtasks; a subtask needs its parent named too
    #[arg(
        value_name = "ID",
        required_unless_present = "all",
        conflicts_with = "all"
    )]
    pub ids: Vec<String>,
    /// Every ticket of the Project: every Worktree and status, archived included
    #[arg(long)]
    pub all: bool,
}

#[derive(Debug, Args)]
#[command(group(clap::ArgGroup::new("place").required(true).multiple(false)
    .args(["before", "after", "first", "last"])))]
pub struct ReorderArgs {
    pub id: String,
    /// Place just before this sibling
    #[arg(long)]
    pub before: Option<String>,
    /// Place just after this sibling
    #[arg(long)]
    pub after: Option<String>,
    /// Place first in its sibling set
    #[arg(long)]
    pub first: bool,
    /// Place last in its sibling set
    #[arg(long)]
    pub last: bool,
}

#[derive(Debug, Args)]
#[command(group(clap::ArgGroup::new("target").required(true).multiple(false)
    .args(["worktree", "root"])))]
pub struct MoveArgs {
    /// A top-level ticket; its subtasks move with it
    pub id: String,
    /// Move to the Worktree at this path
    #[arg(long)]
    pub worktree: Option<PathBuf>,
    /// Move to the root checkout
    #[arg(long)]
    pub root: bool,
}

#[derive(Debug, Args)]
pub struct ReleaseArgs {
    /// The ticket to release
    pub id: String,
    #[command(flatten)]
    pub handoff: TextArg<Handoff>,
}

#[derive(Debug, Args)]
pub struct StartArgs {
    /// The ticket to claim
    #[arg(required_unless_present = "next", conflicts_with = "next")]
    pub id: Option<String>,
    /// Claim the first Available ticket instead
    #[arg(long)]
    pub next: bool,
    /// With --next: whose tickets to pick from; defaults to the caller's Role
    #[arg(long = "for", value_enum)]
    pub for_who: Option<ForWho>,
    /// Take over this ticket if its claim is stale (untouched for --older-than)
    #[arg(long, requires = "id", conflicts_with = "next")]
    pub reclaim: bool,
    /// With --reclaim: how long a claim must be untouched, as `Nd`, `Nh`, `Nm` or an RFC 3339
    /// timestamp. Default 4h
    #[arg(long, value_name = "WHEN", requires = "reclaim")]
    pub older_than: Option<String>,
}

#[derive(Debug, Args)]
pub struct DecisionsArgs {
    /// Open Decisions, the default listing. Ordered by how
    /// many linked unfinished tickets (draft, ready or active, not archived)
    /// each has, highest first, then oldest. The count is a plain count of
    /// linked tickets, not only those this Decision alone blocks.
    #[arg(long)]
    pub open: bool,
    /// The ledger of decided Decisions, newest first, with answer, rationale,
    /// who decided, when, and every linked ticket. Superseded ones are hidden
    /// unless --include-superseded.
    #[arg(long, conflicts_with = "open")]
    pub decided: bool,
    /// With --decided: only Decisions decided at or after this time: `Nd`, `Nh`, `Nm` or an
    /// RFC 3339 timestamp. Applies before --limit
    #[arg(long, value_name = "WHEN", requires = "decided")]
    pub since: Option<String>,
    /// With --decided: only Decisions whose question, answer or rationale contains this text
    /// (case-insensitive for ASCII letters; `%` and `_` match themselves)
    #[arg(long, value_name = "TEXT", requires = "decided")]
    pub search: Option<String>,
    /// With --decided: default 50
    #[arg(long, requires = "decided")]
    pub limit: Option<u32>,
    /// With --decided: also list superseded Decisions, with the Decision that replaced them
    #[arg(long, requires = "decided")]
    pub include_superseded: bool,
    /// A Decision belongs to a Project, so --all-worktrees equals the default
    #[command(flatten)]
    pub scope: ScopeArgs,
}

#[derive(Debug, Args, Default)]
pub struct ListArgs {
    /// Repeatable; default draft, ready and active
    #[arg(long, value_enum)]
    pub status: Vec<Status>,
    #[arg(long = "for", value_enum)]
    pub for_who: Option<ForWho>,
    /// Only tickets claimed by this caller
    #[arg(long)]
    pub mine: bool,
    /// Default 50
    #[arg(long)]
    pub limit: Option<u32>,
    /// Only tickets done at or after this time: `Nd`, `Nh`, `Nm` or an RFC 3339 timestamp.
    /// Applies before --limit, so recent done tickets are not cut off by position.
    #[arg(long, value_name = "WHEN")]
    pub done_since: Option<String>,
    #[command(flatten)]
    pub scope: ScopeArgs,
    /// Include archived tickets
    #[arg(long)]
    pub archived: bool,
    /// Only the subtasks of this ticket
    #[arg(long)]
    pub parent: Option<String>,
    /// Only blocked tickets
    #[arg(long, conflicts_with = "available")]
    pub blocked: bool,
    /// Only Available tickets: ready, unblocked and first among siblings
    #[arg(long)]
    pub available: bool,
    /// Only active tickets whose claim has not been touched for --older-than
    #[arg(long)]
    pub stale: bool,
    /// With --stale: `Nd`, `Nh`, `Nm` or an RFC 3339 timestamp. Default 4h
    #[arg(long, value_name = "WHEN", requires = "stale")]
    pub older_than: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GraphFormat {
    Text,
    Mermaid,
}

#[derive(Debug, Args)]
pub struct GraphArgs {
    /// Repeatable; default draft, ready and active
    #[arg(long, value_enum)]
    pub status: Vec<Status>,
    #[arg(long = "for", value_enum)]
    pub for_who: Option<ForWho>,
    #[command(flatten)]
    pub scope: ScopeArgs,
    /// Include archived tickets
    #[arg(long)]
    pub archived: bool,
    /// `mermaid` prints a flowchart to paste into docs; cannot be combined with --json
    #[arg(long, value_enum, default_value_t = GraphFormat::Text)]
    pub format: GraphFormat,
    /// Draw with ASCII instead of Unicode glyphs
    #[arg(long)]
    pub ascii: bool,
}

/// Plan the unfinished tickets into parallel dependency streams. Unlike the
/// other reads, `streams` spans the whole Project by default, so
/// `--all-worktrees` is accepted but redundant.
#[derive(Debug, Args)]
pub struct StreamsArgs {
    /// Pack the plan into at most N streams; default one per chain
    #[arg(long, value_name = "N")]
    pub agents: Option<usize>,
    /// Repeatable; default draft, ready and active
    #[arg(long, value_enum)]
    pub status: Vec<Status>,
    #[arg(long = "for", value_enum)]
    pub for_who: Option<ForWho>,
    #[command(flatten)]
    pub scope: ScopeArgs,
    /// Include archived tickets
    #[arg(long)]
    pub archived: bool,
    /// Draw with ASCII instead of Unicode glyphs
    #[arg(long)]
    pub ascii: bool,
}

#[derive(Debug, Args)]
pub struct EditArgs {
    pub id: String,
    #[command(flatten)]
    pub title: TitleFlag<Title>,
    #[command(flatten)]
    pub description: TextArg<Description>,
    #[command(flatten)]
    pub plan: TextArg<Plan>,
    /// Add to the end of --description / --plan instead of replacing it
    #[arg(long)]
    pub append: bool,
    /// Reassign; an agent may only reassign to human. Releases an active claim.
    #[arg(long = "for", value_enum)]
    pub for_who: Option<ForWho>,
    /// Make the ticket a subtask of another top-level ticket of the same Project. The ticket keeps its row but gets a new id, and takes the parent's Worktree.
    #[arg(long, value_name = "ID", conflicts_with = "no_parent")]
    pub parent: Option<String>,
    /// Promote a subtask to a top-level ticket (new id, same Worktree; `scree move` can then relocate it)
    #[arg(long)]
    pub no_parent: bool,
}

#[derive(Debug, Subcommand, belay_core::Specs)]
pub enum ProjectCommand {
    /// Point a Project at a moved root path
    #[belay(writes, needs_dir, hidden_from_skill)]
    Relink { old: PathBuf, new: PathBuf },
}

#[derive(Debug, Subcommand, belay_core::Specs)]
pub enum CriteriaCommand {
    /// Add an acceptance criterion (text, or `-` for stdin; an empty read is an error); numbers are per ticket and never reused
    #[belay(writes)]
    Add {
        id: String,
        #[command(flatten)]
        criterion: PositionalText<Criterion>,
    },
    /// Remove a criterion by reference, e.g. SCR-12#2
    #[belay(writes)]
    Rm { target: String },
}

#[derive(Debug, Subcommand, belay_core::Specs)]
pub enum DepCommand {
    /// ID becomes blocked by BLOCKER; a cycle or cross-Project edge is refused
    #[belay(writes)]
    Add { id: String, blocker: String },
    /// Remove the edge; a missing edge is not an error
    #[belay(writes)]
    Rm { id: String, blocker: String },
}

#[derive(Debug, Subcommand, belay_core::Specs)]
pub enum CommentCommand {
    /// Add a comment (text, or `-` for stdin; an empty read is an error)
    #[belay(writes)]
    Add {
        id: String,
        #[command(flatten)]
        body: PositionalText<Body>,
    },
    /// Delete any comment by its id, including ones scree wrote
    #[belay(writes)]
    Rm { id: String, comment_id: i64 },
    /// Replace the body of a comment, keeping its id and author (text, or `-` for stdin)
    #[belay(writes)]
    Edit {
        id: String,
        comment_id: i64,
        #[command(flatten)]
        body: PositionalText<Body>,
    },
}

#[derive(Debug, Subcommand, belay_core::Specs)]
pub enum DecisionCommand {
    /// Ask a human a question or choice, linked to a ticket, instead of a ticket with a "decide X" criterion; ids are D-<n> per Project (KEY-D-<n> names another Project)
    #[belay(writes)]
    Add {
        ticket: String,
        #[command(flatten)]
        question: PositionalText<Question>,
        #[command(flatten)]
        options: RepeatedText<OptionText>,
        /// The recommended option, by its 1-based number
        #[arg(long, value_name = "N")]
        recommend: Option<usize>,
    },
    /// Link a decision to another ticket of its Project; a cross-Project link is refused
    #[belay(writes, needs_dir)]
    Link { id: String, ticket: String },
    /// Remove the link; a missing link is not an error
    #[belay(writes, needs_dir)]
    Unlink { id: String, ticket: String },
    /// Human only: answer with TEXT, pick an offered option with --option N, or take the recommendation with --accept; an agent is refused
    #[belay(writes, needs_dir, human_only)]
    Answer {
        id: String,
        #[command(flatten)]
        answer: OptionalPositionalText<Answer>,
        /// Take the offered option with this 1-based number as the answer
        #[arg(long, value_name = "N", conflicts_with_all = ["accept", "answer"])]
        option: Option<usize>,
        #[command(flatten)]
        rationale: TextArg<Rationale>,
        /// Take the recommended option as the answer
        #[arg(long, conflicts_with = "answer")]
        accept: bool,
    },
    /// Mark a decided decision as replaced by another decision of the same Project
    #[belay(writes, needs_dir)]
    Supersede {
        id: String,
        #[arg(long, value_name = "ID")]
        by: String,
    },
}

#[derive(Debug, Subcommand, belay_core::Specs)]
pub enum Command {
    /// Create a ticket
    #[belay(writes, needs_dir)]
    Add(AddArgs),
    /// Print one ticket in full
    #[belay(reads)]
    Show { id: String },
    /// Write the named tickets and their subtasks, or with --all every ticket of the Project, to stdout as one JSON document
    #[belay(reads, needs_dir)]
    Export(ExportArgs),
    /// Load a `scree export` file into the current Project as new tickets, skipping records already in the database; exits 1 when it skipped any
    #[belay(writes, needs_dir)]
    Import {
        /// The export file
        file: PathBuf,
    },
    /// List tickets
    #[belay(writes, needs_dir)]
    List(ListArgs),
    /// Draw the dependency graph of the listed tickets
    #[belay(writes, needs_dir)]
    Graph(GraphArgs),
    /// Plan the backlog into parallel dependency streams
    #[belay(writes, needs_dir)]
    Streams(StreamsArgs),
    /// Change a ticket's title, description, plan or assignee
    #[belay(writes)]
    Edit(EditArgs),
    /// Draft to ready
    #[belay(writes)]
    Ready { id: String },
    /// Ready back to draft
    #[belay(writes)]
    Draft { id: String },
    /// Claim a ready ticket atomically
    #[belay(writes, needs_dir)]
    Start(StartArgs),
    /// The first Available ticket for the caller's Role
    #[belay(writes, needs_dir)]
    Next(NextArgs),
    /// Move a ticket relative to a sibling, or first or last
    #[belay(writes)]
    Reorder(ReorderArgs),
    /// Move a ticket and its subtasks to another Worktree of its Project
    #[belay(writes, needs_dir)]
    Move(MoveArgs),
    /// Active back to ready; clears the claim
    #[belay(writes)]
    Release(ReleaseArgs),
    /// Mark done; refused while a criterion is unchecked unless --force
    #[belay(writes, needs_dir)]
    Done {
        id: String,
        #[arg(long)]
        force: bool,
        /// Also link this commit (repeatable); HEAD is linked automatically inside a git repo
        #[arg(long = "commit", value_name = "SHA")]
        commits: Vec<String>,
    },
    /// Link commits to a ticket after the fact
    #[belay(writes, needs_dir)]
    Link {
        id: String,
        #[arg(required = true, num_args = 1.., value_name = "SHA")]
        shas: Vec<String>,
    },
    /// Abandon with a reason (text, or `-` for stdin; an empty read is an error), stored as a comment
    #[belay(writes)]
    Abandon {
        id: String,
        #[command(flatten)]
        reason: PositionalText<Reason>,
    },
    /// Done or abandoned back to ready
    #[belay(writes)]
    Reopen { id: String },
    /// Add or remove acceptance criteria
    #[command(subcommand)]
    Criteria(CriteriaCommand),
    /// Mark a criterion checked, e.g. SCR-12#2, with optional evidence
    #[belay(writes)]
    Check {
        target: String,
        #[command(flatten)]
        evidence: TextArg<Evidence>,
    },
    /// Clear a criterion's check and its evidence
    #[belay(writes)]
    Uncheck { target: String },
    /// Add or remove dependencies between tickets
    #[command(subcommand)]
    Dep(DepCommand),
    /// Add or delete comments
    #[command(subcommand)]
    Comment(CommentCommand),
    /// Questions a human must answer, shared by tickets
    #[command(subcommand)]
    Decision(DecisionCommand),
    /// The queue of open Decisions awaiting a human answer
    #[belay(writes, needs_dir)]
    Decisions(DecisionsArgs),
    /// Manage Projects
    #[command(subcommand)]
    #[belay(hidden_from_skill)]
    Project(ProjectCommand),
    /// Archive or abandon tickets of closed Worktrees; honours the global --project
    #[belay(writes, needs_dir, hidden_from_skill)]
    Sweep {
        /// Report what would change and write nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Print the agent SKILL.md; --check PATH exits 1 when the file differs
    #[belay(local, needs_dir, hidden_from_skill)]
    Skill {
        #[arg(long, value_name = "PATH")]
        check: Option<PathBuf>,
    },
    /// Open the interactive terminal UI
    #[belay(local, needs_dir)]
    Tui,
    /// Serve the web UI in a browser (loopback by default; for humans)
    #[command(
        args_conflicts_with_subcommands = true,
        override_usage = "scree web [OPTIONS] [COMMAND]"
    )]
    #[belay(local)]
    Web {
        #[command(subcommand)]
        command: Option<WebCommand>,
        #[arg(long, default_value_t = 7733)]
        port: u16,
        #[arg(long, default_value = "127.0.0.1")]
        bind: String,
        /// Required to bind a non-loopback address: no login, anyone who can
        /// reach it can read and change tickets
        #[arg(long = "i-know-this-is-open")]
        i_know_this_is_open: bool,
    },
    /// Hide a ticket (and its subtasks) from list without --archived
    #[belay(writes, hidden_from_skill)]
    Archive { id: String },
    /// Undo archive; a subtask of an archived parent is refused
    #[belay(writes, hidden_from_skill)]
    Unarchive { id: String },
}

#[derive(Subcommand, Debug, belay_core::Specs)]
pub enum WebCommand {
    /// Print the running web server's URL (exit 3 if none runs)
    #[belay(reads)]
    Status,
}
