//! The schema of a fresh board and the pinned text of its migrations. Tests 3 and 4 are in
//! `src/migrate.rs`: they need a list of migrations of their own.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection;
use sha2::{Digest, Sha256};
use wzdr_core::model::{Duty, Settings};
use wzdr_store::Store;

const KERNEL_SHA256: &str = "4d8517239ad146cc5429723c453dffb70031593693c9dd30548caf4163f99f40";
const DELIVERABLES_SHA256: &str =
    "9d151a9898854c5dde8c80107a26dc3b84bff7f86d804cb7d0206d10665abc96";

fn names(conn: &Connection, kind: &str) -> Vec<String> {
    let mut statement = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = ?1 AND name NOT LIKE 'sqlite_%'
             ORDER BY name",
        )
        .unwrap();
    statement.query_map([kind], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
}

#[test]
fn t1_a_fresh_database_holds_the_schema_and_its_seed() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("wzdr.db");
    let store = Store::open(&path, &home.path().join("backups"), 1).unwrap();
    let conn = Connection::open(&path).unwrap();

    assert_eq!(
        names(&conn, "table"),
        [
            "cards",
            "comments",
            "deliverables",
            "events",
            "lead",
            "projects",
            "requests",
            "roles",
            "runs",
            "schema_migrations",
            "settings",
            "tokens"
        ]
    );
    assert_eq!(
        names(&conn, "index"),
        [
            "cards_by_column",
            "comments_by_card",
            "events_by_card",
            "events_by_kind",
            "one_active_run_per_card",
            "one_current_deliverable",
            "one_run_per_instance",
            "requests_open",
            "runs_by_card",
            "runs_by_harness"
        ]
    );

    let roles = store.roles().unwrap();
    let seed: Vec<_> = roles
        .iter()
        .map(|r| (r.name.as_str(), r.duty, r.max_instances, r.harness.as_str(), r.builtin))
        .collect();
    // The caps of plan §5: the seed is the only place they are written.
    assert_eq!(
        seed,
        [
            ("qc", Duty::Review, 2, "claude-code", true),
            ("researcher", Duty::Work, 1, "claude-code", true),
            ("worker", Duty::Work, 2, "claude-code", true),
        ]
    );
    assert!(roles.iter().all(|r| r.active && r.prompt.is_empty() && r.skills.is_empty()));

    // Reading `settings()` alone would not see a missing row: it falls back on the default.
    let rows: u32 = conn.query_row("SELECT count(*) FROM settings", [], |r| r.get(0)).unwrap();
    assert_eq!(
        rows as usize,
        Settings::KEYS.len() - 2,
        "every key but `lead.project` and `ui.language`"
    );
    assert_eq!(store.settings().unwrap(), Settings::default());

    let lead = store.lead_state().unwrap();
    assert_eq!((lead.harness, lead.session, lead.cursor), (None, None, 0));
    assert_eq!(store.schema_version().unwrap(), 2);
    assert_eq!(store.last_event_id().unwrap(), 0, "the seed is not journaled");
}

#[test]
fn t2_the_migrations_are_the_ones_released() {
    let text = include_str!("../migrations/0001_kernel.sql");
    let sum: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sum, KERNEL_SHA256, "a merged migration is never edited: add a new one");
    let text = include_str!("../migrations/0002_deliverables.sql");
    let sum: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sum, DELIVERABLES_SHA256, "a merged migration is never edited: add a new one");
}

#[test]
fn a_database_is_reopened_and_copied_with_what_it_holds() {
    let home = tempfile::tempdir().unwrap();
    let (path, backups) = (home.path().join("wzdr.db"), home.path().join("backups"));
    let first = Store::open(&path, &backups, 1).unwrap();
    first.set_setting(&wzdr_core::model::Actor::Human, "dispatcher.max_runs", "5", 2).unwrap();
    drop(first);

    let store = Store::open(&path, &backups, 3).unwrap();
    assert_eq!(store.settings().unwrap().max_runs, 5);
    assert!(!backups.exists(), "nothing pending, nothing to back up");

    let copy = home.path().join("copy.db");
    store.backup(&copy).unwrap();
    let copy = Store::open(&copy, &backups, 4).unwrap();
    assert_eq!(copy.settings().unwrap().max_runs, 5);
}
