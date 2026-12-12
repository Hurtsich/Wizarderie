//! The windows of time the logbook reads: the runs and the events of a window, and the indexes that
//! serve them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection;
use wzdr_core::model::{Actor, NewCard, NewProject};
use wzdr_store::Store;

const DAY: i64 = 86_400_000;
const USER: Actor = Actor::Human;

/// A board in a file, with a card created each day for four days and a run each day.
fn four_days() -> (tempfile::TempDir, Store, std::path::PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("wzdr.db");
    let store = Store::open(&path, &home.path().join("backups"), 1).unwrap();
    let project = NewProject {
        slug: "demo".into(),
        name: "Demo".into(),
        repo: "/srv/demo".into(),
        main_branch: None,
        verify_cmd: None,
    };
    store.create_project(&USER, &project, 1).unwrap();
    let new = NewCard {
        project: "demo".into(),
        title: "A card".into(),
        description: String::new(),
        status: None,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    let conn = Connection::open(&path).unwrap();
    for day in 1..=4 {
        let card = store.create_card(&USER, &new, day * DAY).unwrap().id;
        store.comment(&USER, card, "hello", day * DAY + 1).unwrap();
        let ended = day * DAY + 1000;
        conn.execute(
            "INSERT INTO runs (card_id, kind, role, instance, harness, entry_seq, started_at, ended_at,
                               outcome, cause)
             VALUES (?1, 'work', 'worker', ?2, 'claude-code', 1, ?3, ?4, 'succeeded', 'delivered')",
            rusqlite::params![card, day, day * DAY, ended],
        )
        .unwrap();
    }
    (home, store, path)
}

#[test]
fn t10_a_window_returns_its_rows_only() {
    let (_home, store, _) = four_days();
    let (from, to) = (2 * DAY - 5, 3 * DAY + 5);
    let runs = store.runs_between(from, to, 100).unwrap();
    assert_eq!(runs.iter().map(|r| r.started_at).collect::<Vec<_>>(), [2 * DAY, 3 * DAY]);
    // A run that started before the window and ends inside it overlaps it.
    let runs = store.runs_between(2 * DAY + 500, 2 * DAY + 600, 100).unwrap();
    assert_eq!(runs.len(), 1);
    let events = store.events_between(from, to, &["card.created"], 100).unwrap();
    assert_eq!(events.iter().map(|e| e.at).collect::<Vec<_>>(), [2 * DAY, 3 * DAY]);
    // Several kinds, oldest first.
    let both = store.events_between(from, to, &["card.created", "card.commented"], 100).unwrap();
    assert_eq!(both.len(), 4);
    assert!(both.windows(2).all(|w| w[0].at <= w[1].at));
    // The limit keeps the newest.
    let newest = store.events_between(0, 5 * DAY, &["card.created"], 2).unwrap();
    assert_eq!(newest.iter().map(|e| e.at).collect::<Vec<_>>(), [3 * DAY, 4 * DAY]);
    let newest = store.runs_between(0, 5 * DAY, 1).unwrap();
    assert_eq!(newest.len(), 1);
    assert_eq!(newest[0].started_at, 4 * DAY);
    // The last events, ascending.
    let last = store.last_events(2).unwrap();
    assert_eq!(last.len(), 2);
    assert!(last[0].id < last[1].id);
    assert_eq!(last[1].id, store.last_event_id().unwrap());
    assert!(store.last_events(0).unwrap().is_empty());
}

/// The plan of the two statements, as the store words them.
#[test]
fn t10_the_two_new_indexes_serve_the_windows() {
    let (_home, _store, path) = four_days();
    let conn = Connection::open(path).unwrap();
    let plan = |sql: String, params: &[i64]| -> String {
        let mut statement = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows = statement
            .query_map(rusqlite::params_from_iter(params), |row| row.get::<_, String>(3))
            .unwrap();
        rows.map(Result::unwrap).collect::<Vec<_>>().join(" | ")
    };
    let runs = plan(wzdr_store::runs_between_sql(), &[0, DAY, 100]);
    assert!(runs.contains("runs_by_start"), "{runs}");
    let events = plan(wzdr_store::events_between_sql(2), &[0, DAY, 100, 0, 0]);
    assert!(events.contains("events_by_at"), "{events}");
}
