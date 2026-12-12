//! The commands `mkTool` runs on a tool: `skill`, `skill --check <PATH>` and
//! `completions <shell>`.

use std::path::Path;
use std::process::ExitCode;

const SKILL: &str = "fixture skill\n";

fn is_current(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|text| text == SKILL.as_bytes())
}

// This crate has no dependencies, so it reads arguments and writes output
// without belay-cli.
#[allow(clippy::disallowed_methods, clippy::disallowed_macros)]
fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [command] if command == "skill" => {
            print!("{SKILL}");
            ExitCode::SUCCESS
        }
        [command, shell]
            if command == "completions" && ["bash", "zsh", "fish"].iter().any(|s| shell == s) =>
        {
            println!("# fixture completions");
            ExitCode::SUCCESS
        }
        [command, flag, path] if command == "skill" && flag == "--check" => {
            if is_current(Path::new(path)) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        _ => ExitCode::from(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_not_current() {
        assert!(!is_current(Path::new("no-such-file")));
    }
}
