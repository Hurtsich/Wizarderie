//! The versioned schema (plan §6.4): numbered files, a checksum for each applied one, a snapshot before
//! a database that holds data is changed.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use wzdr_core::error::Error;
use wzdr_core::model::Timestamp;

use crate::{BUSY, db, sha256_hex};

pub(crate) struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

/// In order, without a gap. A merged entry's file is never edited (GC5).
pub(crate) const MIGRATIONS: &[Migration] = &[
    Migration { version: 1, name: "kernel", sql: include_str!("../migrations/0001_kernel.sql") },
    Migration {
        version: 2,
        name: "deliverables",
        sql: include_str!("../migrations/0002_deliverables.sql"),
    },
    Migration {
        version: 3,
        name: "requests",
        sql: include_str!("../migrations/0003_requests.sql"),
    },
    Migration { version: 4, name: "home", sql: include_str!("../migrations/0004_home.sql") },
    Migration {
        version: 5,
        name: "projects",
        sql: include_str!("../migrations/0005_projects.sql"),
    },
    Migration { version: 6, name: "specs", sql: include_str!("../migrations/0006_specs.sql") },
    Migration {
        version: 7,
        name: "repositories",
        sql: include_str!("../migrations/0007_repositories.sql"),
    },
    Migration { version: 8, name: "ops", sql: include_str!("../migrations/0008_ops.sql") },
    Migration {
        version: 9,
        name: "pull_requests",
        sql: include_str!("../migrations/0009_pull_requests.sql"),
    },
    Migration {
        version: 10,
        name: "run_verify",
        sql: include_str!("../migrations/0010_run_verify.sql"),
    },
];

/// The number of the last migration this binary holds.
pub const SCHEMA_VERSION: u32 = {
    // The list is numbered 1, 2, 3… without a gap (`run` refuses another one): its length is its
    // last number. A list that long does not exist.
    assert!(MIGRATIONS.len() <= u32::MAX as usize);
    MIGRATIONS.len() as u32
};

const TABLE: &str = "CREATE TABLE IF NOT EXISTS schema_migrations (
  version    INTEGER PRIMARY KEY,
  name       TEXT NOT NULL,
  checksum   TEXT NOT NULL,
  applied_at INTEGER NOT NULL
)";

/// Brings the database to the last of `migrations`. `backups` is `None` for a database in memory.
pub(crate) fn run(
    conn: &mut Connection,
    migrations: &[Migration],
    backups: Option<&Path>,
    now: Timestamp,
) -> Result<(), Error> {
    for (expected, migration) in (1..).zip(migrations) {
        if migration.version != expected {
            return Err(Error::Internal(format!(
                "migration {expected} is missing or doubled: number the migrations 1, 2, 3…"
            )));
        }
    }
    conn.execute_batch(TABLE).map_err(db)?;
    let applied = applied(conn)?;
    for (expected, (version, checksum)) in (1u32..).zip(&applied) {
        let Some(migration) = migrations.get(*version as usize - 1) else {
            return Err(Error::Internal(format!(
                "the database is at version {version}, newer than this program knows: \
                 run the newer version of the tool, or restore a backup"
            )));
        };
        if *version != expected {
            return Err(Error::Internal(format!(
                "the database lacks migration {expected}: restore a backup"
            )));
        }
        if *checksum != sha256_hex(migration.sql.as_bytes()) {
            return Err(Error::Internal(format!(
                "migration {:04}_{} differs from the one applied to this database: restore the \
                 file as it was released, a schema change is a new migration",
                migration.version, migration.name
            )));
        }
    }
    let pending = &migrations[applied.len()..];
    if let (Some(first), Some(folder), false) = (pending.first(), backups, applied.is_empty()) {
        std::fs::create_dir_all(folder)
            .map_err(|e| Error::Internal(format!("the backup folder cannot be made: {e}")))?;
        snapshot(conn, &folder.join(format!("wzdr-before-{:04}-{now}.db", first.version)))?;
    }
    for migration in pending {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(db)?;
        tx.execute_batch(migration.sql).map_err(db)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, checksum, applied_at) VALUES (?1, ?2, ?3, ?4)",
            params![migration.version, migration.name, sha256_hex(migration.sql.as_bytes()), now],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
    }
    Ok(())
}

/// `(version, checksum)` of what is applied, oldest first.
fn applied(conn: &Connection) -> Result<Vec<(u32, String)>, Error> {
    let mut statement = conn
        .prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")
        .map_err(db)?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).map_err(db)?;
    rows.collect::<Result<_, _>>().map_err(db)
}

/// A consistent copy of the whole database in a new file.
pub(crate) fn snapshot(conn: &Connection, to: &Path) -> Result<(), Error> {
    let to =
        to.to_str().ok_or_else(|| Error::Invalid("the path of a backup must be UTF-8".into()))?;
    conn.execute("VACUUM INTO ?1", [to]).map_err(db)?;
    Ok(())
}

/// A consistent copy of the database at `db` in the new file `to`, through a read-only connection:
/// nothing is migrated, a server may be running.
pub fn backup_file(db_path: &Path, to: &Path) -> Result<(), Error> {
    let conn =
        Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db)?;
    conn.busy_timeout(BUSY).map_err(db)?;
    snapshot(&conn, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Migration =
        Migration { version: 2, name: "fake", sql: "CREATE TABLE fake (id INTEGER)" };

    fn kernel() -> Migration {
        let first = &MIGRATIONS[0];
        Migration { version: first.version, name: first.name, sql: first.sql }
    }

    fn message(result: Result<(), Error>) -> String {
        match result {
            Err(Error::Internal(message)) => message,
            other => panic!("expected an internal error, got {other:?}"),
        }
    }

    #[test]
    fn t3_a_rewritten_or_unknown_migration_is_refused() {
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn, &[kernel()], None, 1).unwrap();

        let edited = Migration { sql: "-- edited", ..kernel() };
        let refusal = message(run(&mut conn, &[edited], None, 2));
        assert!(refusal.contains("0001_kernel"), "{refusal}");

        conn.execute("INSERT INTO schema_migrations VALUES (9, 'later', 'x', 3)", []).unwrap();
        let refusal = message(run(&mut conn, &[kernel()], None, 4));
        assert!(refusal.contains("newer"), "{refusal}");

        conn.execute("DELETE FROM schema_migrations WHERE version = 1", []).unwrap();
        conn.execute("UPDATE schema_migrations SET version = 2", []).unwrap();
        let refusal = message(run(&mut conn, &[kernel(), SECOND], None, 5));
        assert!(refusal.contains("lacks migration 1"), "{refusal}");

        // A list that is itself wrong, on a database nobody has touched.
        let mut conn = Connection::open_in_memory().unwrap();
        let gap = Migration { version: 3, ..SECOND };
        assert!(message(run(&mut conn, &[kernel(), gap], None, 1)).contains("missing or doubled"));
        let double = Migration { version: 1, ..SECOND };
        assert!(
            message(run(&mut conn, &[kernel(), double], None, 1)).contains("missing or doubled")
        );
    }

    #[test]
    fn t4_a_database_with_data_is_backed_up_before_it_is_migrated() {
        let home = tempfile::tempdir().unwrap();
        let backups = home.path().join("backups");
        let mut conn = Connection::open(home.path().join("wzdr.db")).unwrap();

        run(&mut conn, &[kernel()], Some(&backups), 1).unwrap();
        assert!(!backups.exists(), "an empty database has nothing to keep");

        run(&mut conn, &[kernel(), SECOND], Some(&backups), 7).unwrap();
        let files: Vec<_> =
            std::fs::read_dir(&backups).unwrap().map(|f| f.unwrap().file_name()).collect();
        assert_eq!(files, ["wzdr-before-0002-7.db"]);
        let copy = Connection::open(backups.join("wzdr-before-0002-7.db")).unwrap();
        assert_eq!(applied(&copy).unwrap().len(), 1, "the copy is the database before");
        assert_eq!(applied(&conn).unwrap().len(), 2);
    }
}
