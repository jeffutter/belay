use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use belay_core::{Categorize, Category, Diagnostics, Env, Render, ToolInfo};
use belay_sqlite::{
    Database, Error, resolve_path,
    rusqlite::{Connection, functions::FunctionFlags},
    write,
};

/// The four schema steps of a document review tool: a realistic history.
static REVIEW: [&str; 4] = [
    include_str!("fixtures/review_v1.sql"),
    include_str!("fixtures/review_v2.sql"),
    include_str!("fixtures/review_v3.sql"),
    include_str!("fixtures/review_v4.sql"),
];

const REVIEW_TABLES: [&str; 6] = [
    "artifacts",
    "revisions",
    "blobs",
    "revision_files",
    "comments",
    "embeds",
];

/// One row in each of the review tool's tables, as they stand at version 3.
const REVIEW_ROWS: &str = "
    INSERT INTO artifacts VALUES ('a1','markdown',NULL,'n',NULL,NULL,NULL,'t','t');
    INSERT INTO revisions VALUES ('a1',1,'agent','agent',NULL,'t');
    INSERT INTO blobs VALUES ('deadbeef',x'00');
    INSERT INTO revision_files VALUES ('a1',1,'n.md','text/markdown',1,'deadbeef');
    INSERT INTO comments (artifact_id,revision,author,role,body,created_at,status)
        VALUES ('a1',1,'reviewer','reviewer','hi','t','open');
    INSERT INTO embeds VALUES ('a1',1,0,'a1',1,0);
";

/// A comment on a revision that does not exist.
const ORPHAN_COMMENT: &str = "
    INSERT INTO comments (artifact_id,revision,author,role,body,created_at)
        VALUES ('gone',1,'reviewer','reviewer','hi','t')
";

fn database(migrations: &'static [&'static str]) -> Database {
    Database {
        migrations,
        setup: |_| Ok(()),
    }
}

/// A temporary directory and the path of a database that is not yet in it.
fn scratch() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tool.db");
    (dir, path)
}

fn integer(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn count(conn: &Connection, table: &str) -> i64 {
    integer(conn, &format!("SELECT count(*) FROM {table}"))
}

fn version(conn: &Connection) -> u32 {
    Database::schema_version(conn).unwrap()
}

fn schema(conn: &Connection) -> Vec<(String, Option<String>)> {
    conn.prepare("SELECT name, sql FROM sqlite_master ORDER BY name")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

// Path resolution.

const TOOL: ToolInfo = ToolInfo {
    name: "tool",
    env_prefix: "TOOL",
    human_role: None,
    version: "0.0.0",
};

fn environment(vars: &[(&str, &str)]) -> Env {
    Env {
        vars: vars
            .iter()
            .map(|&(name, value)| (name.to_owned(), OsString::from(value)))
            .collect(),
        ..Env::default()
    }
}

fn resolved(flag: Option<&str>, vars: &[(&str, &str)]) -> PathBuf {
    resolve_path(&TOOL, flag.map(Path::new), &environment(vars)).unwrap()
}

#[test]
fn the_database_path_comes_from_the_first_source_that_is_set() {
    let all = [
        ("TOOL_DB", "/env.db"),
        ("XDG_DATA_HOME", "/xdg"),
        ("HOME", "/home/u"),
    ];
    assert_eq!(resolved(Some("/flag.db"), &all), Path::new("/flag.db"));
    assert_eq!(resolved(None, &all), Path::new("/env.db"));
    assert_eq!(resolved(None, &all[1..]), Path::new("/xdg/tool/tool.db"));
    assert_eq!(
        resolved(None, &all[2..]),
        Path::new("/home/u/.local/share/tool/tool.db")
    );
    assert_eq!(
        resolved(None, &[("XDG_DATA_HOME", "data"), ("HOME", "/home/u")]),
        Path::new("/home/u/.local/share/tool/tool.db")
    );

    let error = resolve_path(&TOOL, None, &Env::default()).unwrap_err();
    assert_eq!(error.category(), Category::Storage);
    assert_eq!(
        error.to_string(),
        "cannot locate the database: set --db, TOOL_DB, XDG_DATA_HOME or HOME"
    );
}

#[test]
fn empty_path_values_are_unset() {
    let vars = [("TOOL_DB", ""), ("XDG_DATA_HOME", ""), ("HOME", "/home/u")];
    assert_eq!(
        resolved(Some(""), &vars),
        Path::new("/home/u/.local/share/tool/tool.db")
    );
    let empty = environment(&[("TOOL_DB", ""), ("XDG_DATA_HOME", ""), ("HOME", "")]);
    let error = resolve_path(&TOOL, None, &empty).unwrap_err();
    assert!(matches!(error, Error::Location { .. }), "{error:?}");
}

#[test]
fn path_variables_need_not_be_utf8() {
    let raw = OsStr::from_bytes(b"/data/\xff.db");
    let mut env = Env::default();
    env.vars.insert("TOOL_DB".to_owned(), raw.to_owned());
    assert_eq!(resolve_path(&TOOL, None, &env).unwrap(), Path::new(raw));

    let base = OsStr::from_bytes(b"/data/\xff");
    for (variable, below) in [
        ("XDG_DATA_HOME", "tool/tool.db"),
        ("HOME", ".local/share/tool/tool.db"),
    ] {
        let mut env = Env::default();
        env.vars.insert(variable.to_owned(), base.to_owned());
        assert_eq!(
            resolve_path(&TOOL, None, &env).unwrap(),
            Path::new(base).join(below)
        );
    }
}

// Opening and migrating.

#[test]
fn a_fresh_database_is_created_current_and_configured() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a/b/tool.db");
    let database = Database {
        migrations: &REVIEW,
        setup: |conn| conn.pragma_update(None, "auto_vacuum", "FULL"),
    };

    let conn = database.open(&path).unwrap();

    assert_eq!(version(&conn), 4);
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    assert_eq!(integer(&conn, "PRAGMA foreign_keys"), 1);
    assert_eq!(integer(&conn, "PRAGMA busy_timeout"), 5000);
    assert_eq!(integer(&conn, "PRAGMA auto_vacuum"), 1);
    assert!(dir.path().join("a/b/tool.db.migrate.lock").exists());

    drop(conn);
    let reopened = database.open(&path).unwrap();
    assert_eq!(version(&reopened), 4);
    assert_eq!(integer(&reopened, "PRAGMA foreign_keys"), 1);
}

#[test]
fn every_older_version_upgrades_to_the_newest() {
    let (_dir, fresh_path) = scratch();
    let fresh = schema(&database(&REVIEW).open(&fresh_path).unwrap());

    for from in 0..REVIEW.len() {
        let (_dir, path) = scratch();
        let old = database(&REVIEW[..from]).open(&path).unwrap();
        assert_eq!(version(&old) as usize, from);
        drop(old);

        let conn = database(&REVIEW).open(&path).unwrap();
        assert_eq!(version(&conn), 4, "from {from}");
        assert_eq!(schema(&conn), fresh, "from {from}");
    }
}

#[test]
fn rebuilding_a_parent_table_keeps_every_child_row() {
    let (_dir, path) = scratch();
    let old = database(&REVIEW[..3]).open(&path).unwrap();
    old.execute_batch(REVIEW_ROWS).unwrap();
    drop(old);

    let conn = database(&REVIEW).open(&path).unwrap();

    assert_eq!(version(&conn), 4);
    for table in REVIEW_TABLES {
        assert_eq!(count(&conn, table), 1, "{table}");
    }
    assert_eq!(integer(&conn, "PRAGMA foreign_keys"), 1);
}

#[test]
fn a_step_can_call_a_function_that_setup_registers() {
    let (_dir, path) = scratch();
    let database = Database {
        migrations: &["CREATE TABLE t(x); INSERT INTO t VALUES (answer())"],
        setup: |conn| {
            conn.create_scalar_function("answer", 0, FunctionFlags::SQLITE_UTF8, |_| Ok(42))
        },
    };
    let conn = database.open(&path).unwrap();
    assert_eq!(integer(&conn, "SELECT x FROM t"), 42);
}

#[test]
fn a_newer_database_is_refused_and_left_unchanged() {
    let (dir, path) = scratch();
    // Not in WAL mode, so a switch made before the refusal would show.
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE t(x); PRAGMA user_version = 9")
        .unwrap();
    drop(conn);
    let before = fs::read(&path).unwrap();

    let error = database(&REVIEW).open(&path).unwrap_err();

    assert!(
        matches!(
            error,
            Error::SchemaTooNew {
                found: 9,
                supported: 4
            }
        ),
        "{error:?}"
    );
    assert_eq!(error.category(), Category::Storage);
    assert_eq!(
        error.to_string(),
        "database schema version 9 is newer than this binary supports (4); upgrade the program"
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

/// Upgrades a database at version 3 that already holds `rows`, expects the
/// foreign key refusal and checks that nothing changed.
fn assert_upgrade_refused(migrations: &'static [&'static str], rows: &str, broken: usize) {
    let (_dir, path) = scratch();
    let old = database(&REVIEW[..3]).open(&path).unwrap();
    old.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    old.execute_batch(rows).unwrap();
    let schema_before = schema(&old);
    let counts_before = REVIEW_TABLES.map(|table| count(&old, table));
    drop(old);

    let error = database(migrations).open(&path).unwrap_err();

    assert_eq!(error.category(), Category::Storage);
    let message = error.to_string();
    let Error::ForeignKeys {
        path: reported,
        total,
        rows,
    } = error
    else {
        panic!("{error:?}");
    };
    assert_eq!(reported, path);
    assert_eq!(total, broken);
    assert_eq!(rows.lines().count(), broken.min(10), "{rows}");
    let file = path.display();
    assert_eq!(
        message,
        format!(
            "{broken} rows in {file} break a foreign key, so it was not upgraded. List them \
             with: sqlite3 {file} 'PRAGMA foreign_key_check'. Back the file up, delete or \
             correct those rows, and run the command again.\n{rows}"
        )
    );

    let conn = database(&REVIEW[..3]).open_read_only(&path).unwrap();
    assert_eq!(version(&conn), 3);
    assert_eq!(schema(&conn), schema_before);
    assert_eq!(
        REVIEW_TABLES.map(|table| count(&conn, table)),
        counts_before
    );
}

#[test]
fn a_violation_already_present_stops_the_upgrade() {
    let rows = format!("{REVIEW_ROWS} {ORPHAN_COMMENT}");
    assert_upgrade_refused(&REVIEW, &rows, 1);
}

#[test]
fn a_violation_made_by_a_step_stops_the_upgrade() {
    static BREAKING: [&str; 5] = [
        REVIEW[0],
        REVIEW[1],
        REVIEW[2],
        REVIEW[3],
        "DELETE FROM revisions",
    ];
    // With foreign keys off the delete leaves the three child rows behind.
    assert_upgrade_refused(&BREAKING, REVIEW_ROWS, 3);
}

#[test]
fn the_foreign_key_error_lists_at_most_ten_rows() {
    let rows = [ORPHAN_COMMENT; 12].join(";");
    assert_upgrade_refused(&REVIEW, &rows, 12);
}

#[test]
fn a_failing_step_rolls_back_the_whole_upgrade() {
    let (_dir, path) = scratch();
    let database = database(&["CREATE TABLE a(x)", "INSERT INTO nowhere VALUES (1)"]);

    let error = database.open(&path).unwrap_err();

    assert!(matches!(error, Error::Sqlite(_)), "{error:?}");
    let conn = Connection::open(&path).unwrap();
    assert_eq!(version(&conn), 0);
    assert_eq!(schema(&conn), []);
}

// Two processes upgrading at once.

const RACE_DB: &str = "BELAY_SQLITE_RACE_DB";
const RACE_READY: &str = "BELAY_SQLITE_RACE_READY";
const RACE_BARRIER: &str = "BELAY_SQLITE_RACE_BARRIER";
const RACE_DEADLINE: Duration = Duration::from_secs(20);

/// A step slow enough that two upgrades started together overlap.
static ONCE: [&str; 1] = ["CREATE TABLE once(x); INSERT INTO once VALUES (sleep_ms(500))"];

fn racing_database() -> Database {
    Database {
        migrations: &ONCE,
        setup: |conn| {
            conn.create_scalar_function("sleep_ms", 1, FunctionFlags::SQLITE_UTF8, |context| {
                let millis: u32 = context.get(0)?;
                thread::sleep(Duration::from_millis(millis.into()));
                Ok(millis)
            })
        },
    }
}

fn wait_for(path: &Path) {
    let deadline = Instant::now() + RACE_DEADLINE;
    while !path.exists() {
        assert!(Instant::now() < deadline, "no {}", path.display());
        thread::sleep(Duration::from_millis(1));
    }
}

/// One side of the race, run as a process of its own.
#[test]
#[ignore = "run by two_concurrent_upgrades_run_the_step_once"]
fn race_helper() {
    let (Some(database), Some(ready), Some(barrier)) = (
        env::var_os(RACE_DB),
        env::var_os(RACE_READY),
        env::var_os(RACE_BARRIER),
    ) else {
        return;
    };
    fs::write(ready, []).unwrap();
    wait_for(Path::new(&barrier));
    racing_database().open(Path::new(&database)).unwrap();
}

#[test]
fn two_concurrent_upgrades_run_the_step_once() {
    let (dir, path) = scratch();
    let barrier = dir.path().join("barrier");
    let helpers = ["first", "second"].map(|name| {
        let ready = dir.path().join(name);
        let child = Command::new(env::current_exe().unwrap())
            .args(["--exact", "race_helper", "--ignored", "--nocapture"])
            .env(RACE_DB, &path)
            .env(RACE_READY, &ready)
            .env(RACE_BARRIER, &barrier)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        (ready, child)
    });
    for (ready, _) in &helpers {
        wait_for(ready);
    }
    fs::write(&barrier, []).unwrap();

    let outputs = helpers.map(|(_, child)| child.wait_with_output().unwrap());

    for output in outputs {
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let conn = Connection::open(&path).unwrap();
    assert_eq!(count(&conn, "once"), 1);
    assert_eq!(version(&conn), 1);
}

// Writing.

#[test]
fn write_commits_on_ok_and_rolls_back_on_an_error() {
    let (_dir, path) = scratch();
    let mut conn = database(&["CREATE TABLE t(x)"]).open(&path).unwrap();

    let failed: Result<(), Error> = write(&mut conn, |tx| {
        tx.execute("INSERT INTO t VALUES (1)", [])?;
        Err(Error::Migration("boom".to_owned()))
    });
    assert!(matches!(failed, Err(Error::Migration(_))), "{failed:?}");
    assert_eq!(count(&conn, "t"), 0);

    let inserted = write(&mut conn, |tx| -> Result<usize, Error> {
        Ok(tx.execute("INSERT INTO t VALUES (1)", [])?)
    })
    .unwrap();
    assert_eq!(inserted, 1);
    assert_eq!(count(&conn, "t"), 1);
}

#[test]
fn write_takes_the_write_lock_before_the_first_statement() {
    let (_dir, path) = scratch();
    let database = database(&["CREATE TABLE t(x)"]);
    let mut first = database.open(&path).unwrap();
    let second = database.open(&path).unwrap();
    second.busy_timeout(Duration::ZERO).unwrap();

    write(&mut first, |_| -> Result<(), Error> {
        let refused = second.execute_batch("BEGIN IMMEDIATE").unwrap_err();
        assert!(matches!(Error::from(refused), Error::Busy(_)));
        Ok(())
    })
    .unwrap();
}

#[test]
fn write_reports_a_held_write_lock_as_busy() {
    let (_dir, path) = scratch();
    let database = database(&["CREATE TABLE t(x)"]);
    let holder = database.open(&path).unwrap();
    let mut conn = database.open(&path).unwrap();
    conn.busy_timeout(Duration::ZERO).unwrap();
    holder.execute_batch("BEGIN IMMEDIATE").unwrap();

    let error = write(&mut conn, |_| -> Result<(), Error> {
        panic!("ran without the write lock")
    })
    .unwrap_err();

    assert_eq!(error.category(), Category::Busy);
    assert_eq!(error.to_string(), "database busy");
}

// Reading.

#[test]
fn read_only_opening_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub/tool.db");

    let error = database(&REVIEW).open_read_only(&path).unwrap_err();

    assert!(matches!(error, Error::Sqlite(_)), "{error:?}");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn read_only_opening_accepts_an_old_version_without_changing_it() {
    let (_dir, path) = scratch();
    drop(database(&REVIEW[..2]).open(&path).unwrap());
    let database = Database {
        migrations: &REVIEW,
        setup: |_| panic!("setup ran on a read-only connection"),
    };

    let conn = database.open_read_only(&path).unwrap();

    assert_eq!(version(&conn), 2);
    assert_eq!(integer(&conn, "PRAGMA busy_timeout"), 5000);
    assert!(conn.execute_batch("CREATE TABLE t(x)").is_err());
}

#[test]
fn read_only_opening_refuses_a_newer_database() {
    let (_dir, path) = scratch();
    drop(database(&REVIEW).open(&path).unwrap());

    let error = database(&REVIEW[..3]).open_read_only(&path).unwrap_err();

    assert!(
        matches!(
            error,
            Error::SchemaTooNew {
                found: 4,
                supported: 3
            }
        ),
        "{error:?}"
    );
}

#[test]
fn report_describes_a_missing_database_without_creating_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub/tool.db");

    let report = database(&REVIEW).report(&path);

    assert_eq!(report.path, path.to_str().unwrap());
    assert_eq!(report.schema_version, None);
    assert_eq!(report.supported, 4);
    assert_eq!(report.problem.as_deref(), Some("missing"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn report_compares_the_version_with_the_supported_one() {
    let (_dir, path) = scratch();
    drop(database(&REVIEW[..3]).open(&path).unwrap());

    for (supported, problem) in [
        (3, None),
        (4, Some("behind")),
        (2, Some("newer than supported")),
    ] {
        let report = database(&REVIEW[..supported]).report(&path);
        assert_eq!(report.schema_version, Some(3));
        assert_eq!(report.supported as usize, supported);
        assert_eq!(report.problem.as_deref(), problem);
    }
}

#[test]
fn report_gives_the_error_and_its_cause_for_an_unreadable_file() {
    let (_dir, path) = scratch();
    fs::write(&path, "this is not a database, only some text\n".repeat(20)).unwrap();

    let report = database(&REVIEW).report(&path);

    assert_eq!(report.schema_version, None);
    let problem = report.problem.unwrap();
    assert!(
        problem.starts_with("database error: file is not a database"),
        "{problem}"
    );
}

#[test]
fn report_serializes_a_path_that_is_not_utf8() {
    let dir = tempfile::tempdir().unwrap();
    // Not created: macOS refuses such a name.
    let path = dir.path().join(OsStr::from_bytes(b"\xff.db"));
    let diagnostics = Diagnostics {
        database: Some(database(&REVIEW).report(&path)),
        ..Diagnostics::default()
    };

    let json = diagnostics.json().unwrap();

    assert!(json.contains("\u{fffd}.db"), "{json}");
    assert!(json.contains(r#""problem":"missing""#), "{json}");
}
