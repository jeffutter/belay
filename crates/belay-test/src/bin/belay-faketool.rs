//! A small tool that passes every check of `check_binary`, for that function's
//! own tests. Started under the name `broken-<check name>`, it gets that one
//! behavior wrong.

use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use belay_core::{
    AGENT_MARKERS, Category, Env, Format, FormatReason, IdentityFlags, Role, Status, ToolInfo,
    decide, resolve,
};
use serde_json::json;

const TOOL: ToolInfo = ToolInfo {
    name: "faketool",
    env_prefix: "FAKETOOL",
    human_role: Some("human"),
    version: env!("CARGO_PKG_VERSION"),
};

const SKILL: &str = "---\nname: faketool\n---\n\nA tool for tests.\n";

#[derive(Default)]
struct Arguments {
    json: bool,
    text: bool,
    role: Option<Role>,
    /// The `--check` of `skill`.
    check: Option<PathBuf>,
    words: Vec<OsString>,
}

/// A failure: its category and message.
type Failure = (Category, String);

fn main() -> ExitCode {
    let mut raw = env::args_os();
    // The name the tool was started under. `current_exe` would resolve a link.
    let started_as = raw.next().unwrap_or_default();
    let broken = Path::new(&started_as)
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("broken-"))
        .unwrap_or_default()
        .to_owned();
    let env = Env {
        vars: env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
            .collect(),
        stdin_tty: io::stdin().is_terminal(),
        stdout_tty: io::stdout().is_terminal(),
        stderr_tty: io::stderr().is_terminal(),
    };

    let mut arguments = Arguments::default();
    let outcome = parse(&mut arguments, raw).and_then(|()| run(&broken, &arguments, &env));
    match outcome {
        Ok(status) => ExitCode::from(status),
        Err(failure) => report(&broken, &arguments, &env, failure),
    }
}

fn usage(message: &str) -> Failure {
    (Category::Usage, message.to_owned())
}

/// Fills `arguments`. The flags are accepted in any position, and those read
/// before a usage error still choose its format.
fn parse(
    arguments: &mut Arguments,
    mut raw: impl Iterator<Item = OsString>,
) -> Result<(), Failure> {
    while let Some(word) = raw.next() {
        match word.to_str() {
            Some("--json") => arguments.json = true,
            Some("--text") => arguments.text = true,
            Some("--role") => {
                let role = raw.next();
                arguments.role = match role.as_ref().and_then(|role| role.to_str()) {
                    Some("agent") => Some(Role::Agent),
                    Some("human") => Some(Role::Human),
                    _ => return Err(usage("--role takes agent or human")),
                };
            }
            Some("--check") => {
                let path = raw.next().ok_or_else(|| usage("--check takes a path"))?;
                arguments.check = Some(path.into());
            }
            Some(flag) if flag.starts_with('-') => {
                return Err(usage(&format!("unknown flag {flag}")));
            }
            _ => arguments.words.push(word),
        }
    }
    Ok(())
}

/// The format of one output stream. `is_tty` says whether it is a terminal, and
/// `errors` whether it is standard error.
fn format(
    broken: &str,
    arguments: &Arguments,
    env: &Env,
    is_tty: bool,
    errors: bool,
) -> Result<Format, Failure> {
    let mut env = env.clone();
    let mut text = arguments.text;
    match broken {
        "marker" => {
            env.vars.remove("PI_CODING_AGENT");
        }
        "format-flags" => text = false,
        "format-variable" => {
            env.vars.remove("FAKETOOL_FORMAT");
        }
        "role-format" if arguments.role == Some(Role::Human) => {
            for marker in AGENT_MARKERS {
                env.vars.remove(marker);
            }
        }
        _ => {}
    }
    let (format, reason) = decide(arguments.json, text, &TOOL, &env, is_tty)
        .map_err(|error| (Category::Usage, error.to_string()))?;
    let wrong = match broken {
        "error-text-control" if errors && reason == FormatReason::Terminal => Format::Json,
        "error-marker" if errors && is_tty && matches!(reason, FormatReason::Marker(_)) => {
            Format::Text
        }
        "text-control" if !errors && reason == FormatReason::Terminal => Format::Json,
        "role-format-agent" if !errors && is_tty && arguments.role == Some(Role::Agent) => {
            Format::Json
        }
        _ => format,
    };
    Ok(wrong)
}

fn run(broken: &str, arguments: &Arguments, env: &Env) -> Result<u8, Failure> {
    let flags = IdentityFlags {
        role: arguments.role,
        ..IdentityFlags::default()
    };
    resolve(&TOOL, &flags, env, false).map_err(|error| (Category::Usage, error.to_string()))?;
    let format = format(broken, arguments, env, env.stdout_tty, false)?;
    let print = |json: serde_json::Value, text: &str| match format {
        Format::Json => emit(&format!("{json}\n")),
        Format::Text => emit(&format!("{text}\n")),
    };

    let words: Vec<_> = arguments.words.iter().map(|word| word.to_str()).collect();
    match (words.as_slice(), &arguments.check) {
        ([Some("ok")], None) => {
            require_isolation(env)?;
            print(json!({ "ok": true }), "ok")?;
            Ok(Status::Done.exit())
        }
        ([Some("skill")], None) => {
            match broken {
                "skill-empty" => {}
                "skill-header" => emit("A tool for tests.\n")?,
                _ => emit(SKILL)?,
            }
            Ok(Status::Done.exit())
        }
        ([Some("skill")], Some(path)) => {
            let installed = fs::read(path).map_err(|error| {
                let message = format!("cannot read {}: {error}", path.display());
                (Category::Storage, message)
            })?;
            // An empty or headerless skill is current when it is what was
            // printed, so only a look at the printed text can fail it.
            let expected: &[u8] = match broken {
                "skill-empty" => b"",
                "skill-header" => b"A tool for tests.\n",
                _ => SKILL.as_bytes(),
            };
            let current = installed == expected;
            let state = if current { "current" } else { "different" };
            print(json!({ "state": state }), state)?;
            let accepted = match broken {
                "skill-stale" => true,
                "skill-current" => false,
                _ => current,
            };
            let status = if accepted {
                Status::Done
            } else {
                Status::Findings
            };
            Ok(status.exit())
        }
        _ => Err(usage("expected ok, or skill [--check <PATH>]")),
    }
}

/// Fails unless the caller of `ok` cut it off from its own settings: the data
/// locations lie inside the working directory, and the variables that would
/// change a result are unset.
fn require_isolation(env: &Env) -> Result<(), Failure> {
    let fail = |message: String| (Category::Failure, message);
    let directory = env::current_dir()
        .map_err(|error| fail(format!("cannot read the working directory: {error}")))?;
    for name in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "FAKETOOL_DB",
    ] {
        let inside = env
            .get_os(name)
            .is_some_and(|path| Path::new(path).starts_with(&directory));
        if !inside {
            return Err(fail(format!("{name} is not inside the working directory")));
        }
    }
    for name in [
        "FAKETOOL_ROLE",
        "CLAUDE_CODE_SESSION_ID",
        "NO_COLOR",
        "GIT_DIR",
        "GIT_INDEX_FILE",
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_DIRS",
    ] {
        if env.get_os(name).is_some() {
            return Err(fail(format!("{name} is set")));
        }
    }
    Ok(())
}

fn emit(text: &str) -> Result<(), Failure> {
    io::stdout().write_all(text.as_bytes()).map_err(|error| {
        let message = format!("cannot write the result: {error}");
        (Category::Storage, message)
    })
}

/// Writes a failure to standard error and returns its exit status.
fn report(
    broken: &str,
    arguments: &Arguments,
    env: &Env,
    (category, message): Failure,
) -> ExitCode {
    // The format cannot be worked out when it is itself the failure.
    let format = format(broken, arguments, env, env.stderr_tty, true).unwrap_or(Format::Json);
    let line = match format {
        Format::Json => {
            let code = category.code();
            json!({ "error": { "code": code, "message": message } }).to_string()
        }
        Format::Text => format!("error: {message}"),
    };
    // There is nowhere left to report a failure to write this.
    let _ = writeln!(io::stderr(), "{line}");
    if broken == "parse-error" && category == Category::Usage && !env.stderr_tty {
        return ExitCode::from(Category::Failure.exit());
    }
    ExitCode::from(category.exit())
}
