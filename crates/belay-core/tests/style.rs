//! `Style::from_env`: the color rule, measured on an environment alone.

use std::{collections::HashMap, ffi::OsString};

use belay_core::{Env, Style};

fn env(stdout_tty: bool, no_color: Option<&str>) -> Env {
    let mut vars = HashMap::new();
    if let Some(value) = no_color {
        vars.insert("NO_COLOR".to_string(), OsString::from(value));
    }
    Env {
        vars,
        stdin_tty: false,
        stdout_tty,
        stderr_tty: false,
    }
}

#[test]
fn color_needs_a_terminal_and_no_color_flag() {
    assert!(Style::from_env(&env(true, None)).color);
    assert!(!Style::from_env(&env(false, None)).color);
    assert!(!Style::from_env(&env(true, Some("1"))).color);
    // Set but empty reads as unset, as everywhere else in `Env`.
    assert!(Style::from_env(&env(true, Some(""))).color);
}
