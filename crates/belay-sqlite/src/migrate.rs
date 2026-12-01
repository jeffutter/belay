//! The upgrade itself: the lock that lets one process migrate at a time, and the
//! run of `rusqlite_migration` with its errors put in belay's terms.

use std::{
    fs::{File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rusqlite::{Connection, TransactionBehavior};
use rusqlite_migration::{M, MigrationDefinitionError, Migrations};

use crate::{Database, Error};

const LOCK_RETRY: Duration = Duration::from_millis(25);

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
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => thread::sleep(LOCK_RETRY),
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
/// transaction that is rolled back if any row then breaks a foreign key. The
/// list must not be empty. It leaves `foreign_keys` off.
pub(crate) fn run(
    conn: &mut Connection,
    path: &Path,
    migrations: &'static [&'static str],
) -> Result<(), Error> {
    let mut steps: Vec<M> = migrations.iter().map(|sql| M::up(sql)).collect();
    // One check after the last step covers every row the upgrade leaves behind.
    if let Some(last) = steps.pop() {
        steps.push(last.foreign_key_check());
    }
    // A step that rebuilds a table must not cascade into its children. SQLite
    // ignores this pragma inside a transaction.
    conn.pragma_update(None, "foreign_keys", "OFF")?;
    conn.set_transaction_behavior(TransactionBehavior::Immediate);
    let result = Migrations::new(steps).to_latest(conn);
    conn.set_transaction_behavior(TransactionBehavior::Deferred);
    result.map_err(|error| match error {
        rusqlite_migration::Error::RusqliteError { err, .. } => err.into(),
        rusqlite_migration::Error::ForeignKeyCheck(violations) => Error::ForeignKeys {
            path: path.to_owned(),
            total: violations.len(),
            rows: violations
                .iter()
                .take(10)
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        },
        rusqlite_migration::Error::MigrationDefinition(
            MigrationDefinitionError::DatabaseTooFarAhead,
        ) => match Database::schema_version(conn) {
            Ok(found) => Error::SchemaTooNew {
                found,
                supported: migrations.len() as u32,
            },
            Err(error) => error,
        },
        other => Error::Migration(other.to_string()),
    })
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

    #[test]
    fn a_database_the_library_finds_too_far_ahead_is_too_new() {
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
