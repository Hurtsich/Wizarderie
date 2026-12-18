//! The deliverables' migration and record (tests 1 and 2 of C16).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, CardId, NewCard, NewProject, RunKind};
use wzdr_core::ports::DeliverRequest;
use wzdr_store::{SCHEMA_VERSION, Store};

const KERNEL: &str = include_str!("../migrations/0001_kernel.sql");
const DELIVERABLES_SHA256: &str =
    "9d151a9898854c5dde8c80107a26dc3b84bff7f86d804cb7d0206d10665abc96";

fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn request(card: CardId, element: &str) -> DeliverRequest {
    DeliverRequest {
        card,
        run: None,
        source: String::new(),
        domain: "docs".into(),
        element: element.into(),
        what: Some("the guide".into()),
        by: Actor::Human,
    }
}

#[test]
fn t1_migration_2_applies_to_a_board_with_data_after_a_backup() {
    let home = tempfile::tempdir().unwrap();
    let (path, backups) = (home.path().join("wzdr.db"), home.path().join("backups"));
    // A board as version 1 left it.
    let old = Connection::open(&path).unwrap();
    old.execute_batch(
        "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL,
           checksum TEXT NOT NULL, applied_at INTEGER NOT NULL)",
    )
    .unwrap();
    old.execute_batch(KERNEL).unwrap();
    old.execute("INSERT INTO schema_migrations VALUES (1, 'kernel', ?1, 1)", [sha256(KERNEL)])
        .unwrap();
    old.execute(
        "INSERT INTO projects (slug, name, repo, created_at) VALUES (?1, ?1, '/repo', 1)",
        params!["kept"],
    )
    .unwrap();
    drop(old);

    let store = Store::open(&path, &backups, 7).unwrap();

    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    assert_eq!(store.project("kept").unwrap().name, "kept");
    assert!(store.deliverables("kept", false).unwrap().is_empty());
    let backup = Connection::open(backups.join("wzdr-before-0002-7.db")).unwrap();
    let version: u32 =
        backup.query_row("SELECT max(version) FROM schema_migrations", [], |r| r.get(0)).unwrap();
    assert_eq!(version, 1, "the copy is the board before");
    let applied: String = Connection::open(&path)
        .unwrap()
        .query_row("SELECT checksum FROM schema_migrations WHERE version = 2", [], |r| r.get(0))
        .unwrap();
    assert_eq!(applied, DELIVERABLES_SHA256, "a merged migration is never edited: add a new one");
}

#[test]
fn t2_a_delivery_replaces_the_file_of_its_name_and_no_other() {
    let store = Store::open_in_memory(1).unwrap();
    let project = NewProject {
        slug: "demo".into(),
        name: "Demo".into(),
        repo: "/repo".into(),
        main_branch: None,
        verify_cmd: None,
    };
    store.create_project(&Actor::Human, &project, 1).unwrap();
    let new = NewCard {
        project: "demo".into(),
        title: "t".into(),
        description: String::new(),
        status: None,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    let card = store.create_card(&Actor::Human, &new, 2).unwrap().id;

    // The rule is checked again where the row is written (GC3).
    let stranger = Actor::Agent {
        role: "worker".into(),
        instance: 1,
        run: 1,
        card: card + 1,
        kind: RunKind::Work,
        harness: "claude-code".into(),
    };
    let refused = DeliverRequest { by: stranger, ..request(card, "guide") };
    let answer = store.record_delivery(&refused, "a.txt", 3);
    assert!(matches!(answer, Err(Error::Forbidden(_))), "{answer:?}");
    assert!(store.deliverables("demo", false).unwrap().is_empty());

    let (a, none) = store.record_delivery(&request(card, "guide"), "a.txt", 3).unwrap();
    assert!(none.is_none());
    let (b, _) = store.record_delivery(&request(card, "guide"), "b.txt", 4).unwrap();
    let (elsewhere, _) = store.record_delivery(&request(card, "other"), "a.txt", 5).unwrap();
    let before = store.last_event_id().unwrap();
    let (again, replaced) = store.record_delivery(&request(card, "guide"), "a.txt", 6).unwrap();

    let replaced = replaced.unwrap();
    assert_eq!((replaced.id, replaced.replaced_at), (a.id, Some(6)));
    let marked: Vec<(i64, Option<i64>)> = store
        .deliverables("demo", false)
        .unwrap()
        .iter()
        .map(|row| (row.id, row.replaced_at))
        .collect();
    assert_eq!(marked, [(a.id, Some(6)), (again.id, None), (b.id, None), (elsewhere.id, None)]);
    let ids = |rows: Vec<wzdr_core::ports::Deliverable>| -> Vec<i64> {
        rows.iter().map(|row| row.id).collect()
    };
    assert_eq!(ids(store.deliverables("demo", true).unwrap()), [again.id, b.id, elsewhere.id]);
    assert_eq!(ids(store.element("demo", "docs", "guide").unwrap()), [a.id, again.id, b.id]);

    let events = store.events_after(before, 10).unwrap();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].kind, "deliverable.delivered");
    assert_eq!((events[0].card_id, events[0].actor.as_str()), (Some(card), "user"));
    assert_eq!(
        events[0].data,
        serde_json::json!({"id": again.id, "domain": "docs", "element": "guide",
                           "file": "a.txt", "replaced": a.id})
    );
    let first = &store.events_after(0, 100).unwrap();
    let first = first.iter().find(|e| e.kind == "deliverable.delivered").unwrap();
    assert!(first.data["replaced"].is_null(), "{first:?}");
}
