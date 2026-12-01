//! Assertions on the output of one command.

use std::process::Output;

use belay_core::{Category, Status};
use serde_json::Value;

/// Asserts that a command failed with `category`: it exited with the category's
/// status, wrote nothing to standard output, and the last line of standard error
/// is a JSON error with the category's code. Lines before it, such as warnings,
/// are not read.
///
/// # Panics
///
/// When any of these does not hold.
#[track_caller]
pub fn assert_error(out: &Output, category: Category) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.code() == Some(category.exit().into()),
        "expected exit status {}, got {}\nstderr: {stderr}",
        category.exit(),
        out.status,
    );
    assert!(
        out.stdout.is_empty(),
        "expected nothing on stdout, got: {}",
        String::from_utf8_lossy(&out.stdout),
    );
    let body = stderr
        .lines()
        .last()
        .and_then(|line| serde_json::from_str::<Value>(line).ok());
    assert!(
        body.is_some_and(|body| body["error"]["code"] == category.code()),
        "expected the last line of stderr to be a JSON error with the code {}\nstderr: {stderr}",
        category.code(),
    );
}

/// Asserts that a command printed a result and ended with `status`: it exited
/// with the status's code and wrote something to standard output.
///
/// # Panics
///
/// When either does not hold.
#[track_caller]
pub fn assert_status(out: &Output, status: Status) {
    assert!(
        out.status.code() == Some(status.exit().into()),
        "expected exit status {}, got {}\nstderr: {}",
        status.exit(),
        out.status,
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(
        !out.stdout.is_empty(),
        "expected a result on stdout, got nothing",
    );
}
