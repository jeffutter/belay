//! The behavior of the built tool that a caller relies on.

// The crate is a binary, so its command records and skill are reached by
// compiling the adapter again here. Most of it is unused by the tests.
#[path = "../src/main.rs"]
#[allow(dead_code)]
mod sample;

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::net::TcpListener;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use belay_core::{Category, RolesAllowed, Specs, Status};
use belay_test::{Binary, assert_error, assert_status, check_binary, isolated_command};
use serde_json::{Value, json};
use tempfile::TempDir;

const SAMPLE: &str = env!("CARGO_BIN_EXE_sample");

/// The longest any one process may take.
const LIMIT: Duration = Duration::from_secs(10);

/// The commands that only one role may run, each with arguments that parse.
const ROLE_LIMITED: [(&str, &[&str]); 1] = [("seal", &["seal", "a"])];

/// A temporary directory that holds the database of one test.
struct Notes {
    directory: TempDir,
}

impl Notes {
    fn new() -> Notes {
        Notes {
            directory: tempfile::tempdir().unwrap(),
        }
    }

    fn database(&self) -> PathBuf {
        self.directory.path().join("sample.db")
    }

    /// The tool in this directory, seeing none of the caller's settings. Test
    /// runs inside an agent session carry the markers that isolation removes.
    fn command(&self, args: &[&str]) -> Command {
        let mut command =
            isolated_command(Path::new(SAMPLE), &sample::TOOL, self.directory.path(), &[]);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn start(&self, args: &[&str]) -> Running {
        Running(self.command(args).spawn().unwrap())
    }

    fn run(&self, args: &[&str]) -> Output {
        self.start(args).finish()
    }

    /// The tool with `variables` added on top of the isolated environment.
    fn command_with(&self, args: &[&str], variables: &[(&str, &str)]) -> Command {
        let mut command = self.command(args);
        command.envs(variables.iter().copied());
        command
    }

    fn run_with(&self, args: &[&str], variables: &[(&str, &str)]) -> Output {
        Running(self.command_with(args, variables).spawn().unwrap()).finish()
    }

    /// Runs a command that must succeed, and returns its result.
    fn ok(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert_status(&output, Status::Done);
        result(&output)
    }

    fn only_note(&self) -> Value {
        let mut listed = self.ok(&["list"]);
        let notes = listed["notes"].as_array_mut().unwrap();
        assert_eq!(notes.len(), 1, "{notes:?}");
        notes.remove(0)
    }
}

fn result(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

/// A child process that does not outlive its test.
struct Running(Child);

impl Running {
    /// Waits for the process to end, for at most [`LIMIT`].
    fn wait(&mut self) -> ExitStatus {
        let deadline = Instant::now() + LIMIT;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "the process did not end");
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Waits as [`Running::wait`] does, then reads what is left of the output.
    /// The output of these commands fits in a pipe, so none blocks on it.
    fn finish(mut self) -> Output {
        let status = self.wait();
        let mut stdout = Vec::new();
        if let Some(mut pipe) = self.0.stdout.take() {
            pipe.read_to_end(&mut stdout).unwrap();
        }
        let mut stderr = Vec::new();
        let mut pipe = self.0.stderr.take().unwrap();
        pipe.read_to_end(&mut stderr).unwrap();
        Output {
            status,
            stdout,
            stderr,
        }
    }

    fn is_running(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }

    /// Sends the signal `name`, such as `INT`.
    fn signal(&self, name: &str) {
        // `kill` is a shell builtin, so this needs no program besides the shell.
        let kill = Command::new("sh")
            .args(["-c", &format!("kill -{name} {}", self.0.id())])
            .status()
            .unwrap();
        assert!(kill.success());
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Both fail only for a process that has already been waited for.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_binary_meets_the_shared_contract() {
    check_binary(Binary {
        path: Path::new(SAMPLE),
        tool: &sample::TOOL,
        ok: &["list"],
        bad: &["--nope"],
    });
}

#[test]
fn a_write_from_an_old_revision_conflicts() {
    let notes = Notes::new();
    notes.ok(&["put", "a", "one", "--base", "0"]);
    let before = notes.only_note();

    let second = notes.run(&["put", "a", "two", "--base", "0"]);

    assert_error(&second, Category::Conflict);
    assert_eq!(second.status.code(), Some(5));
    assert_eq!(notes.only_note(), before);
}

#[test]
fn an_agent_may_not_seal() {
    let notes = Notes::new();
    let output = notes.run(&["--role", "agent", "seal", "a"]);

    assert_error(&output, Category::Refused);
    assert_eq!(output.status.code(), Some(4));
    assert!(!notes.database().exists());
}

#[test]
fn a_sealed_note_takes_no_write() {
    let notes = Notes::new();
    notes.ok(&["put", "a", "one", "--base", "0"]);
    notes.ok(&["--role", "human", "seal", "a"]);

    let output = notes.run(&["put", "a", "three", "--base", "1"]);

    assert_error(&output, Category::Refused);
    assert_eq!(notes.only_note()["body"], "one");
}

#[test]
fn each_role_limited_command_refuses_the_other_role() {
    let limited = sample::Command::specs().into_iter().filter_map(|spec| {
        let other = match spec.roles {
            RolesAllowed::Any => return None,
            RolesAllowed::HumanOnly => "agent",
            RolesAllowed::AgentOnly => "human",
        };
        Some((spec.path.join(" "), other))
    });
    for (path, other) in limited {
        let (_, args) = ROLE_LIMITED
            .iter()
            .find(|(name, _)| *name == path)
            .unwrap_or_else(|| panic!("add `{path}` to ROLE_LIMITED"));
        let output = Notes::new().run(&[&["--role", other], *args].concat());
        assert_error(&output, Category::Refused);
    }
}

#[test]
fn a_wait_times_out() {
    let notes = Notes::new();
    notes.ok(&["put", "a", "one", "--base", "0"]);

    let output = notes.run(&["wait", "a", "--after", "1", "--timeout", "1"]);

    assert_status(&output, Status::TimedOut);
    assert_eq!(output.status.code(), Some(7));
    let waited = result(&output);
    assert_eq!(waited["timed_out"], true);
    assert_eq!(waited["note"]["revision"], 1);
}

/// Holds the lock that opening a new database waits for, as a process that is
/// migrating it does. Dropping the file releases it.
fn migration_lock(notes: &Notes) -> File {
    let lock = File::create(notes.directory.path().join("sample.db.migrate.lock")).unwrap();
    lock.lock().unwrap();
    lock
}

#[test]
fn a_wait_times_out_while_the_database_is_locked() {
    let notes = Notes::new();
    let _lock = migration_lock(&notes);

    let output = notes.run(&["wait", "a", "--after", "1", "--timeout", "1"]);

    assert_error(&output, Category::Busy);
}

#[test]
fn an_interrupt_ends_a_wait_while_the_database_is_locked() {
    let notes = Notes::new();
    let _lock = migration_lock(&notes);
    let mut waiting = notes.start(&["wait", "a", "--after", "9", "--timeout", "60"]);
    thread::sleep(Duration::from_millis(500));
    assert!(waiting.is_running());

    waiting.signal("INT");

    let status = waiting.wait();
    assert_eq!(status.signal(), Some(2), "{status:?}");
}

#[test]
fn a_wait_draws_no_progress_without_a_terminal() {
    let notes = Notes::new();
    notes.ok(&["put", "a", "one", "--base", "0"]);

    let output = notes.run(&["wait", "a", "--after", "1", "--timeout", "1"]);

    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
    assert_eq!(result(&output)["timed_out"], true);
}

#[test]
fn a_write_wakes_a_wait() {
    let notes = Notes::new();
    notes.ok(&["put", "a", "one", "--base", "0"]);
    let mut waiting = notes.start(&["wait", "a", "--after", "1"]);
    thread::sleep(Duration::from_millis(300));
    assert!(waiting.is_running());

    notes.ok(&["put", "a", "two", "--base", "1"]);

    let output = waiting.finish();
    assert_status(&output, Status::Done);
    assert_eq!(result(&output)["note"]["revision"], 2);
}

/// Shows that `wait` runs in the runner. The process starts with SIGINT
/// ignored, as a shell starts a background job, so the signal ends it only
/// through the handler of `run_async`, which is tested in belay-cli.
#[test]
fn an_interrupt_ends_a_wait() {
    let notes = Notes::new();
    let mut shell = isolated_command(
        Path::new("/bin/sh"),
        &sample::TOOL,
        notes.directory.path(),
        &[],
    );
    shell
        .args(["-c", r#"trap "" INT; exec "$0" "$@""#, SAMPLE])
        .args(["wait", "a", "--after", "9"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut waiting = Running(shell.spawn().unwrap());
    // The command prints nothing before its handler is installed.
    thread::sleep(Duration::from_millis(500));
    assert!(waiting.is_running());

    waiting.signal("INT");

    let status = waiting.wait();
    assert_eq!(status.signal(), Some(2), "{status:?}");
}

#[test]
fn a_server_is_discovered_until_it_stops() {
    let notes = Notes::new();
    let mut server = notes.start(&["serve", "--port", "0"]);
    let served = served(&mut server);
    let address = served["address"].as_str().unwrap();
    assert_eq!(served["database"], json!(notes.database()));

    assert_eq!(notes.ok(&["status"]), json!({ "address": address }));

    let second = notes.run(&["serve", "--port", "0"]);
    assert_error(&second, Category::Failure);
    assert_eq!(second.status.code(), Some(1));

    let report = &notes.ok(&["doctor"])["server"];
    assert_eq!(report["state"], "running");
    assert_eq!(report["address"], address);
    assert_eq!(report["version"], sample::TOOL.version);

    server.signal("TERM");
    let stopped = server.wait();
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    assert!(!notes.directory.path().join("sample.db.sock").exists());
    assert_error(&notes.run(&["status"]), Category::NotFound);
}

/// The result a started server prints when it is ready. Reading it on a thread
/// fails the test when a server prints nothing, rather than hanging.
fn served(server: &mut Running) -> Value {
    let stdout = server.0.stdout.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line).unwrap();
        // The test has failed already if nothing receives.
        let _ = sender.send(line);
    });
    let line = receiver.recv_timeout(LIMIT).unwrap();
    serde_json::from_str(&line).unwrap_or_else(|error| {
        // A server that failed has said why on standard error.
        let _ = server.0.kill();
        let mut stderr = String::new();
        let mut pipe = server.0.stderr.take().unwrap();
        pipe.read_to_string(&mut stderr).unwrap();
        panic!("{error}: {line:?}\n{stderr}")
    })
}

/// The address a server started with `args` and `variables` says it serves.
fn served_address(args: &[&str], variables: &[(&str, &str)]) -> String {
    let notes = Notes::new();
    let mut server = Running(notes.command_with(args, variables).spawn().unwrap());

    let address = served(&mut server)["address"].as_str().unwrap().to_owned();
    server.signal("TERM");

    let status = server.wait();
    assert!(status.success(), "{status:?}");
    address
}

/// Port 0 picks a free port, so the server cannot lose a port to another
/// process. Any port but the default shows that the variable was read.
#[test]
fn the_server_port_comes_from_the_variable_when_the_flag_is_silent() {
    let address = served_address(&["serve"], &[("SAMPLE_PORT", "0")]);

    assert!(!address.ends_with(":7979"), "{address}");
}

#[test]
fn the_server_port_flag_outranks_the_variable() {
    // Held, so a server that took the port from the variable could not start.
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();

    let address = served_address(&["serve", "--port", "0"], &[("SAMPLE_PORT", &port)]);

    assert!(!address.ends_with(":7979"), "{address}");
}

#[test]
fn an_unusable_server_port_variable_is_a_usage_error() {
    let notes = Notes::new();

    let output = notes.run_with(&["serve"], &[("SAMPLE_PORT", "not-a-port")]);

    assert_error(&output, Category::Usage);
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(text.contains("SAMPLE_PORT"), "{text}");
}

#[test]
fn doctor_creates_nothing() {
    let notes = Notes::new();

    let report = notes.ok(&["doctor"]);

    assert_eq!(report["database"]["problem"], "missing");
    let created: Vec<_> = notes.directory.path().read_dir().unwrap().collect();
    assert!(created.is_empty(), "{created:?}");
}

#[test]
fn a_note_records_the_repository_it_was_written_from() {
    let notes = Notes::new();
    let repository = notes.directory.path().join("repository");
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(["-c", "init.defaultBranch=main"])
            .args(args)
            .current_dir(notes.directory.path())
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q", "repository"]);
    git(&[
        "-C",
        "repository",
        "commit",
        "-qm",
        "Start",
        "--allow-empty",
    ]);

    let output = Running(
        notes
            .command(&["put", "a", "one", "--base", "0"])
            .current_dir(&repository)
            .spawn()
            .unwrap(),
    )
    .finish();

    assert_status(&output, Status::Done);
    let root = repository.canonicalize().unwrap();
    assert_eq!(result(&output)["project_root"], json!(root));
}

#[test]
fn the_skill_shows_the_commands_an_agent_may_see() {
    belay_skill::testing::assert_prose_parses(&sample::skill());

    let output = Notes::new().run(&["--role", "agent", "skill"]);

    assert_status(&output, Status::Done);
    let skill = String::from_utf8(output.stdout).unwrap();
    assert!(skill.contains("\n### `sample seal <NAME>"), "{skill}");
    assert!(
        skill.contains("\nOnly the human role may run this.\n"),
        "{skill}"
    );
    assert!(!skill.contains("\n### `sample serve"), "{skill}");
    // `serve` is not in the skill, so no advice may send an agent to it.
    assert!(!skill.contains("start the server"), "{skill}");
}

#[test]
fn completions_are_printed_for_every_shell() {
    for shell in ["bash", "zsh", "fish", "elvish", "powershell"] {
        let output = Notes::new().run(&["completions", shell]);

        assert_status(&output, Status::Done);
        let script = String::from_utf8(output.stdout).unwrap();
        assert!(script.contains("sample"), "{shell}: {script}");
        assert!(script.contains("put"), "{shell}: {script}");
    }
}

#[test]
fn a_missing_git_is_unavailable_in_both_formats() {
    let notes = Notes::new();
    let empty = notes.directory.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let path = empty.to_str().unwrap();

    let json = notes.run_with(
        &["put", "a", "one", "--base", "0", "--json"],
        &[("PATH", path)],
    );
    assert_error(&json, Category::Unavailable);

    let text = notes.run_with(
        &["put", "a", "one", "--base", "0", "--text"],
        &[("PATH", path)],
    );
    assert_eq!(text.status.code(), Some(6));
    assert!(text.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&text.stderr);
    assert!(stderr.starts_with("error: cannot run git in "), "{stderr}");
}

#[test]
fn doctor_reports_a_missing_git_as_a_problem_in_both_formats() {
    let notes = Notes::new();
    let empty = notes.directory.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let path = empty.to_str().unwrap();

    let json = notes.run_with(&["doctor", "--json"], &[("PATH", path)]);
    assert_status(&json, Status::Findings);
    let report: Value = serde_json::from_slice(&json.stdout).unwrap();
    let problems = report["problems"].as_array().unwrap();
    assert!(
        problems
            .iter()
            .any(|problem| problem.as_str().unwrap().contains("cannot run git")),
        "{report}"
    );
    assert!(report.get("scope").is_none(), "{report}");
    assert!(report.get("database").is_some(), "{report}");

    let text = notes.run_with(&["doctor", "--text"], &[("PATH", path)]);
    assert_status(&text, Status::Findings);
    let stdout = String::from_utf8_lossy(&text.stdout);
    assert!(stdout.contains("problem: cannot run git in "), "{stdout}");
    assert!(stdout.contains("database"), "{stdout}");
}

#[test]
fn a_refusal_of_git_warns_on_put_and_is_a_problem_for_doctor() {
    let notes = Notes::new();
    let repository = notes.directory.path().join("repository");
    let init = Command::new("git")
        .args(["init", "-q"])
        .arg(&repository)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .unwrap();
    assert!(init.success());
    // What `safe.directory` guards against, without a second user.
    let refused = |args: &[&str]| {
        let mut command = notes.command_with(
            args,
            &[
                ("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1"),
                ("GIT_CONFIG_NOSYSTEM", "1"),
            ],
        );
        Running(command.current_dir(&repository).spawn().unwrap()).finish()
    };

    let put = refused(&["put", "a", "one", "--base", "0", "--json"]);
    assert_status(&put, Status::Done);
    assert_eq!(result(&put)["project_root"], json!(null));
    let stderr = String::from_utf8_lossy(&put.stderr);
    assert!(
        stderr.starts_with("warning: project root not recorded: git failed in "),
        "{stderr}"
    );

    let doctor = refused(&["doctor", "--json"]);
    assert_status(&doctor, Status::Findings);
    let report: Value = serde_json::from_slice(&doctor.stdout).unwrap();
    assert!(
        report["problems"][0]
            .as_str()
            .unwrap()
            .contains("safe.directory"),
        "{report}"
    );
}

#[test]
fn schema_prints_the_shape_of_a_result_and_matches_the_real_output() {
    let notes = Notes::new();
    let put = notes.ok(&["put", "a", "one", "--base", "0"]);

    let output = notes.run(&["schema", "note"]);
    assert_status(&output, Status::Done);
    let schema: Value = serde_json::from_slice(&output.stdout).unwrap();
    let properties = schema["properties"].as_object().unwrap();
    for field in put.as_object().unwrap().keys() {
        assert!(
            properties.contains_key(field),
            "{field} is not in the schema"
        );
    }

    let index = notes.run(&["--json", "schema"]);
    let index: Value = serde_json::from_slice(&index.stdout).unwrap();
    let names: Vec<_> = index
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["note", "notes", "note-types"]);
}

#[test]
fn a_text_schema_is_written_unchanged_in_both_formats() {
    let notes = Notes::new();
    let declaration =
        "export interface Note {\n  name: string;\n  body: string;\n  revision: number;\n}\n";
    for args in [
        &["schema", "note-types"][..],
        &["--json", "schema", "note-types"][..],
    ] {
        let output = notes.run(args);
        assert_status(&output, Status::Done);
        assert_eq!(String::from_utf8(output.stdout).unwrap(), declaration);
    }
}

#[test]
fn an_unknown_schema_is_a_usage_error_that_lists_the_valid_names() {
    let notes = Notes::new();
    let output = notes.run(&["schema", "nope"]);

    assert_error(&output, Category::Usage);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stderr.contains("valid: note, notes") || stdout.contains("valid: note, notes"),
        "{stderr}{stdout}"
    );
}

#[test]
fn docs_prints_the_prose_of_a_topic() {
    let notes = Notes::new();
    let output = notes.run(&["docs", "revisions"]);
    assert_status(&output, Status::Done);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        include_str!("../skill/revisions.md")
    );

    let index = notes.run(&["--text", "docs"]);
    assert!(String::from_utf8_lossy(&index.stdout).contains("revisions"));

    let unknown = notes.run(&["docs", "nope"]);
    assert_error(&unknown, Category::Usage);
}

#[test]
fn the_skill_mentions_schema_and_docs() {
    let notes = Notes::new();
    let output = notes.run(&["--role", "agent", "skill"]);
    let skill = String::from_utf8(output.stdout).unwrap();
    assert!(skill.contains("### `sample schema"), "{skill}");
    assert!(skill.contains("### `sample docs"), "{skill}");
}
