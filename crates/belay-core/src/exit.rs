/// What one process exit status means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitRow {
    pub code: u8,
    /// The error codes that end a process with this status. Empty for a status
    /// that no error uses.
    pub names: &'static [&'static str],
    pub meaning: &'static str,
    /// What a caller should do next.
    pub advice: &'static str,
}

const fn row(
    code: u8,
    names: &'static [&'static str],
    meaning: &'static str,
    advice: &'static str,
) -> ExitRow {
    ExitRow {
        code,
        names,
        meaning,
        advice,
    }
}

/// Every exit status of a tool, in order of its code.
pub const EXIT_TABLE: &[ExitRow] = &[
    row(0, &[], "Success", "Read the result on standard output."),
    row(
        1,
        &["failure"],
        "Unexpected error, or a check that found problems",
        "With an error, report it. With a result and no error, read the findings.",
    ),
    row(
        2,
        &["usage"],
        "Malformed command line or request",
        "Fix the command. Run it with --help.",
    ),
    row(
        3,
        &["not_found"],
        "Missing target or no running server",
        "Check the id, or start the server.",
    ),
    row(
        4,
        &["invalid", "refused"],
        "Content rejected, or a rule forbids the action",
        "Read the message. Do not retry unchanged.",
    ),
    row(
        5,
        &["conflict"],
        "Another writer got there first",
        "Read the current state, merge, then retry. Do not drop the check that failed.",
    ),
    row(
        6,
        &["unavailable"],
        "A program the tool needs is missing or cannot run",
        "Install it or enter the dev shell, run `doctor` if the tool has one, then retry.",
    ),
    row(
        7,
        &[],
        "Timed out, and a result is printed",
        "Run the command again to keep waiting.",
    ),
    row(
        8,
        &["storage", "busy"],
        "Database, schema or file system error",
        "Retry once if the code is busy. Otherwise report it.",
    ),
];
