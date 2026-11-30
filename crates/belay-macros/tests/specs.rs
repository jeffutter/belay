//! The derived records against the command tree `clap` builds.

use belay_core::{CommandSpec, RolesAllowed, Specs};
use clap::{Args, CommandFactory, Parser, Subcommand};

#[derive(Parser)]
#[command(name = "tool")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Args)]
struct AddArgs {
    id: String,
}

#[derive(Args)]
struct Scope {
    #[arg(long)]
    all: bool,
}

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    #[belay(reads)]
    Show,
    #[belay(writes)]
    Add(AddArgs),
    #[belay(reads, needs_dir)]
    List {
        #[command(flatten)]
        scope: Scope,
    },

    /// A group marked on the variant.
    #[command(subcommand)]
    Criteria(Criteria),
    /// A group marked on the field.
    Comment {
        #[command(subcommand)]
        action: Comment,
    },
    #[command(subcommand)]
    Outer(Outer),

    /// Flags of its own and an optional subcommand.
    #[belay(local)]
    #[command(args_conflicts_with_subcommands = true)]
    Web {
        #[command(subcommand)]
        command: Option<Web>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Nothing but an optional subcommand, so it runs bare.
    #[belay(reads)]
    Remote {
        #[command(subcommand)]
        command: Option<Web>,
    },

    #[belay(reads)]
    ShowAll,
    #[belay(reads)]
    HTTPServer,
    #[belay(reads)]
    Sha256Sum,
    #[belay(reads)]
    V2,
    #[belay(reads)]
    r#Move,
    #[belay(reads)]
    #[allow(non_camel_case_types)]
    r#type,
    #[belay(reads)]
    #[allow(non_camel_case_types)]
    Snake_case,
    #[belay(reads)]
    #[command(name = "ls-files", about = "List files", after_help = concat!("a", "b"))]
    Files,
    #[command(subcommand, name = "dependency")]
    Dep(Criteria),

    #[belay(hidden_from_skill)]
    #[command(subcommand)]
    Admin(Admin),
    #[belay(hidden_from_skill)]
    Project {
        #[command(subcommand)]
        action: Admin,
    },
    /// Hides only its own record.
    #[belay(local, hidden_from_skill)]
    Daemon {
        #[command(subcommand)]
        command: Option<Web>,
    },
}

#[derive(Subcommand, belay_core::Specs)]
enum Criteria {
    #[belay(writes)]
    Add,
    #[belay(writes)]
    Rm,
}

#[derive(Subcommand, belay_core::Specs)]
enum Comment {
    #[belay(writes)]
    Add { body: String },
    #[belay(reads)]
    List,
}

#[derive(Subcommand, belay_core::Specs)]
enum Outer {
    #[command(subcommand)]
    Middle(Comment),
    Other {
        #[command(subcommand)]
        action: Criteria,
    },
}

#[derive(Subcommand, belay_core::Specs)]
enum Web {
    #[belay(reads)]
    Status,
}

#[derive(Subcommand, belay_core::Specs)]
enum Admin {
    #[belay(writes)]
    Relink,
    /// A visible group stays hidden under a hidden one.
    #[command(subcommand)]
    Nested(Criteria),
}

/// The paths of the commands below `command` that can run.
fn runnable_paths(command: &clap::Command, prefix: &[String], paths: &mut Vec<Vec<String>>) {
    for child in command.get_subcommands() {
        let mut path = prefix.to_vec();
        path.push(child.get_name().to_owned());
        if !child.has_subcommands() || !child.is_subcommand_required_set() {
            paths.push(path.clone());
        }
        runnable_paths(child, &path, paths);
    }
}

#[test]
fn paths_match_the_clap_tree() {
    let mut walked = Vec::new();
    runnable_paths(&Cli::command(), &[], &mut walked);
    walked.sort();

    let mut derived: Vec<Vec<String>> = Command::specs()
        .iter()
        .map(|spec| spec.path.iter().map(|name| name.to_string()).collect())
        .collect();
    derived.sort();

    assert_eq!(derived, walked);
}

#[test]
fn records_follow_declaration_order_with_parents_first() {
    let paths: Vec<String> = Command::specs()
        .iter()
        .map(|spec| spec.path.join(" "))
        .collect();

    assert_eq!(
        paths,
        [
            "show",
            "add",
            "list",
            "criteria add",
            "criteria rm",
            "comment add",
            "comment list",
            "outer middle add",
            "outer middle list",
            "outer other add",
            "outer other rm",
            "web",
            "web status",
            "remote",
            "remote status",
            "show-all",
            "http-server",
            "sha256-sum",
            "v2",
            "move",
            "type",
            "snake-case",
            "ls-files",
            "dependency add",
            "dependency rm",
            "admin relink",
            "admin nested add",
            "admin nested rm",
            "project relink",
            "project nested add",
            "project nested rm",
            "daemon",
            "daemon status",
        ]
    );
}

#[derive(Subcommand, belay_core::Specs)]
enum Keys {
    #[belay(reads)]
    Reads,
    #[belay(writes)]
    Writes,
    #[belay(local)]
    Local,
    #[belay(reads, mcp)]
    Mcp,
    #[belay(reads, needs_dir)]
    NeedsDir,
    #[belay(reads, human_only)]
    HumanOnly,
    #[belay(reads, agent_only)]
    AgentOnly,
    #[belay(reads, hidden_from_skill)]
    Hidden,
    #[belay(hidden_from_skill, agent_only, needs_dir, mcp, writes)]
    Combined,
}

/// The record of a `reads` command with no optional key.
fn plain(path: &[&'static str]) -> CommandSpec {
    CommandSpec {
        path: path.to_vec(),
        mcp: false,
        roles: RolesAllowed::Any,
        needs_dir: false,
        writes: false,
        in_skill: true,
        local: false,
    }
}

#[test]
fn each_key_sets_its_field() {
    assert_eq!(
        Keys::specs(),
        [
            plain(&["reads"]),
            CommandSpec {
                writes: true,
                ..plain(&["writes"])
            },
            CommandSpec {
                local: true,
                ..plain(&["local"])
            },
            CommandSpec {
                mcp: true,
                ..plain(&["mcp"])
            },
            CommandSpec {
                needs_dir: true,
                ..plain(&["needs-dir"])
            },
            CommandSpec {
                roles: RolesAllowed::HumanOnly,
                ..plain(&["human-only"])
            },
            CommandSpec {
                roles: RolesAllowed::AgentOnly,
                ..plain(&["agent-only"])
            },
            CommandSpec {
                in_skill: false,
                ..plain(&["hidden"])
            },
            CommandSpec {
                mcp: true,
                roles: RolesAllowed::AgentOnly,
                needs_dir: true,
                writes: true,
                in_skill: false,
                ..plain(&["combined"])
            },
        ]
    );
}

/// The records of the commands under `group`.
fn under(group: &str) -> Vec<CommandSpec> {
    Command::specs()
        .into_iter()
        .filter(|spec| spec.path[0] == group)
        .collect()
}

#[test]
fn a_hidden_group_hides_every_level_below_it_in_both_placements() {
    for group in ["admin", "project"] {
        let hidden = |path: &[&'static str]| CommandSpec {
            writes: true,
            in_skill: false,
            ..plain(path)
        };
        assert_eq!(
            under(group),
            [
                hidden(&[group, "relink"]),
                hidden(&[group, "nested", "add"]),
                hidden(&[group, "nested", "rm"]),
            ]
        );
    }
}

#[test]
fn a_hidden_command_leaves_its_subcommands_in_the_skill() {
    assert_eq!(
        under("daemon"),
        [
            CommandSpec {
                local: true,
                in_skill: false,
                ..plain(&["daemon"])
            },
            plain(&["daemon", "status"]),
        ]
    );
}

/// A command set shared by two parents is hidden only under the hidden one.
#[test]
fn hiding_a_group_leaves_other_uses_of_its_commands() {
    assert!(under("criteria").iter().all(|spec| spec.in_skill));
    assert!(under("dependency").iter().all(|spec| spec.in_skill));
}

/// Declares a command set whose subcommand types come from the macro's caller.
macro_rules! forwarded {
    ($group:ty, $optional:ty) => {
        #[derive(Subcommand, belay_core::Specs)]
        enum Forwarded {
            #[command(subcommand)]
            Group($group),
            #[belay(reads)]
            Optional {
                #[command(subcommand)]
                command: $optional,
            },
        }
    };
}

forwarded!(Web, Option<Web>);

#[test]
fn types_forwarded_through_a_macro_keep_their_shape() {
    assert_eq!(
        Forwarded::specs(),
        [
            plain(&["group", "status"]),
            plain(&["optional"]),
            plain(&["optional", "status"]),
        ]
    );
}
