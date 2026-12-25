//! The upgrade itself: the lock that lets one process migrate at a time, and the
//! transaction that applies the steps.

use std::{
    fs::{File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use rusqlite::{
    Connection, ErrorCode, TransactionBehavior,
    hooks::{AuthAction, AuthContext, Authorization},
};

use crate::{Database, Error, RETRY};

/// The lock file of the database at `database`.
pub(crate) fn lock_path(database: &Path) -> PathBuf {
    let mut name = database.as_os_str().to_owned();
    name.push(".migrate.lock");
    name.into()
}

/// Takes an exclusive lock on the file at `path`, creating it if needed, and
/// waits up to `timeout` for another holder. Dropping the file releases the
/// lock. The file is never removed: a process could then lock the old file
/// while another locks its replacement.
pub(crate) fn lock_migration(path: &Path, timeout: Duration) -> Result<File, Error> {
    let failed = |source| Error::Lock {
        path: path.to_owned(),
        source,
    };
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .map_err(failed)?;
    let deadline = Instant::now() + timeout;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => thread::sleep(RETRY),
            Err(TryLockError::WouldBlock) => {
                return Err(Error::LockTimeout {
                    path: path.to_owned(),
                });
            }
            Err(TryLockError::Error(source)) => return Err(failed(source)),
        }
    }
}

/// Applies the steps of `migrations` that the database lacks, in one immediate
/// transaction that is rolled back if a step fails or any row then breaks a
/// foreign key. It leaves `foreign_keys` off and no authorizer set.
///
/// The version is read with the write lock held, so a step runs once even for
/// two processes that do not share the lock file.
pub(crate) fn run(conn: &mut Connection, path: &Path, migrations: &[&str]) -> Result<(), Error> {
    // A step that ended the transaction would keep a part of the upgrade, which
    // nothing could roll back afterwards. So SQLite is told to refuse that
    // while a step runs.
    let in_step = Arc::new(AtomicBool::new(false));
    let refused = Arc::clone(&in_step);
    conn.authorizer(Some(move |context: AuthContext<'_>| match context.action {
        AuthAction::Transaction { .. } if refused.load(Ordering::Relaxed) => Authorization::Deny,
        _ => Authorization::Allow,
    }))?;
    let upgraded = upgrade(conn, path, migrations, &in_step);
    conn.authorizer(None::<fn(AuthContext<'_>) -> Authorization>)?;
    upgraded
}

/// [`run`], setting `in_step` while the SQL of a step executes.
fn upgrade(
    conn: &mut Connection,
    path: &Path,
    migrations: &[&str],
    in_step: &AtomicBool,
) -> Result<(), Error> {
    // A step that rebuilds a table must not cascade into its children. SQLite
    // ignores this pragma inside a transaction.
    conn.pragma_update(None, "foreign_keys", "OFF")?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found = Database::schema_version(&tx)?;
    let supported = migrations.len() as u32;
    if found > supported {
        return Err(Error::SchemaTooNew { found, supported });
    }
    if found == supported {
        return Ok(());
    }
    for (number, step) in (1..).zip(migrations).skip(found as usize) {
        in_step.store(true, Ordering::Relaxed);
        let applied = tx.execute_batch(step);
        in_step.store(false, Ordering::Relaxed);
        applied.map_err(|error| match Error::from(error) {
            Error::Sqlite(error)
                if error.sqlite_error_code()
                    == Some(ErrorCode::AuthorizationForStatementDenied) =>
            {
                Error::Migration(format!(
                    "step {number} of {supported}: a step must not contain BEGIN, COMMIT, \
                         END or ROLLBACK"
                ))
            }
            Error::Sqlite(error) => {
                Error::Migration(format!("step {number} of {supported}: {error}"))
            }
            // Busy says to try again, which the step is not at fault for.
            other => other,
        })?;
    }
    // One check after the last step covers every row the upgrade leaves behind.
    let broken = violations(&tx)?;
    if !broken.is_empty() {
        // Only rows that were broken before the upgrade are there for the
        // user to find and repair once it is rolled back.
        tx.rollback()?;
        let before = violations(conn)?;
        return Err(if before.is_empty() {
            Error::Migration(format!(
                "the upgrade would leave {} rows that break a foreign key, and the database \
                 has none now, so a step of this program is at fault. Nothing was changed; \
                 report this to the authors of the program.\n{}",
                broken.len(),
                first_lines(&broken)
            ))
        } else {
            Error::ForeignKeys {
                path: path.to_owned(),
                total: before.len(),
                rows: first_lines(&before),
            }
        });
    }
    tx.pragma_update(None, "user_version", supported)?;
    Ok(tx.commit()?)
}

fn first_lines(rows: &[String]) -> String {
    rows[..rows.len().min(10)].join("\n")
}

/// A line for each row that breaks a foreign key.
fn violations(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    conn.prepare("SELECT * FROM pragma_foreign_key_check")?
        .query_map([], |row| {
            let table: String = row.get(0)?;
            // A table without rowids has none to give.
            let rowid = match row.get::<_, Option<i64>>(1)? {
                Some(rowid) => format!("row {rowid}"),
                None => "a row".to_owned(),
            };
            let parent: String = row.get(2)?;
            let key: i64 = row.get(3)?;
            Ok(format!(
                "{rowid} of table '{table}' refers to a missing row of '{parent}' \
                 (foreign key {key})"
            ))
        })?
        .collect()
}

#[cfg(test)]
mod tests {
    use belay_core::{Categorize, Category};

    use super::*;

    #[test]
    fn lock_path_appends_to_the_whole_name() {
        assert_eq!(
            lock_path(Path::new("/data/tool.db")),
            Path::new("/data/tool.db.migrate.lock")
        );
    }

    #[test]
    fn a_held_lock_times_out_as_busy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tool.db.migrate.lock");
        let held = lock_migration(&path, Duration::ZERO).unwrap();
        let timeout = Duration::from_millis(100);

        let started = Instant::now();
        let error = lock_migration(&path, timeout).unwrap_err();
        assert!(started.elapsed() >= timeout);
        assert!(matches!(error, Error::LockTimeout { .. }), "{error:?}");
        assert_eq!(error.category(), Category::Busy);

        drop(held);
        lock_migration(&path, Duration::ZERO).unwrap();
        assert!(path.exists());
    }

    /// Set once the upgrade under test has had to wait for the write lock.
    static WAITING: AtomicBool = AtomicBool::new(false);

    /// Correctness must not rest on the lock file: an upgrade that runs while
    /// another writer holds the database applies only what is still missing
    /// when it gets the write lock.
    #[test]
    fn steps_applied_while_waiting_for_the_write_lock_are_not_run_again() {
        const STEPS: &[&str] = &["UPDATE balance SET cents = cents * 100"];
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tool.db");
        let first = Connection::open(&path).unwrap();
        first
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 CREATE TABLE balance(cents); INSERT INTO balance VALUES (5)",
            )
            .unwrap();
        let mut second = Connection::open(&path).unwrap();
        second
            .busy_handler(Some(|_| {
                WAITING.store(true, Ordering::SeqCst);
                thread::sleep(RETRY);
                true
            }))
            .unwrap();
        first
            .execute_batch(&format!(
                "BEGIN IMMEDIATE; {}; PRAGMA user_version = 1",
                STEPS[0]
            ))
            .unwrap();

        thread::scope(|scope| {
            let upgrade = scope.spawn(|| run(&mut second, &path, STEPS));
            while !WAITING.load(Ordering::SeqCst) && !upgrade.is_finished() {
                thread::sleep(Duration::from_millis(1));
            }
            first.execute_batch("COMMIT").unwrap();
            upgrade.join().unwrap().unwrap();
        });

        let cents: i64 = first
            .query_row("SELECT cents FROM balance", [], |row| row.get(0))
            .unwrap();
        assert_eq!(cents, 500);
    }

    #[test]
    fn a_database_found_too_far_ahead_under_the_write_lock_is_too_new() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 9).unwrap();
        let error = run(&mut conn, Path::new("tool.db"), &["CREATE TABLE a(x)"]).unwrap_err();
        assert!(
            matches!(
                error,
                Error::SchemaTooNew {
                    found: 9,
                    supported: 1
                }
            ),
            "{error:?}"
        );
    }
}
