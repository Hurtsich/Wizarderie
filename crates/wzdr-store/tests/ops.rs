//! What the operations pages read, numbered as the card's tests.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::{Connection, params};
use wzdr_core::model::Event;
use wzdr_core::ops::{MAX_PERF_CARDS, MAX_PERF_RUNS, QuotaReading, QuotaSource};
use wzdr_store::{EventFilter, Store};

fn reading(name: &str, used: f64) -> QuotaReading {
    QuotaReading {
        name: name.into(),
        label: Some("Five hours".into()),
        used: Some(used),
        reset_at: Some(1_000),
        status: Some("allowed".into()),
    }
}

/// A store on a file, and a connection beside it to plant the rows of a test.
fn planted() -> (tempfile::TempDir, Store, Connection) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("wzdr.db");
    let store = Store::open(&path, &home.path().join("backups"), 1).unwrap();
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO projects (id, slug, name, repo, created_at) VALUES (1, 'p', 'p', '/repo', 1)",
        [],
    )
    .unwrap();
    (home, store, conn)
}

fn card(conn: &Connection, id: i64, validated_at: Option<i64>, merged_at: Option<i64>) {
    conn.execute(
        "INSERT INTO cards (id, project_id, title, status, position, entered_at, validated_at,
                            merged_at, created_by, created_at, updated_at)
         VALUES (?1, 1, 'a card', 'done', ?1, 1, ?2, ?3, 'user', 1, 1)",
        params![id, validated_at, merged_at],
    )
    .unwrap();
}

#[allow(clippy::too_many_arguments)]
fn run(
    conn: &Connection,
    id: i64,
    card: i64,
    kind: &str,
    started_at: i64,
    ended_at: Option<i64>,
    session: Option<&str>,
    cost: Option<f64>,
) {
    let harness = (kind != "merge").then_some("claude-code");
    conn.execute(
        "INSERT INTO runs (id, card_id, kind, harness, entry_seq, session, started_at, ended_at,
                           outcome, cause, cost_usd)
         VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            id,
            card,
            kind,
            harness,
            session,
            started_at,
            ended_at,
            ended_at.map(|_| "succeeded"),
            ended_at.map(|_| "delivered"),
            cost
        ],
    )
    .unwrap();
}

fn quota_events(store: &Store) -> Vec<Event> {
    let mut events = store.events_after(0, 1_000).unwrap();
    events.retain(|e| e.kind == "harness.quota");
    events
}

#[test]
fn t03_a_quota_reading_is_one_row_and_one_event_when_it_changes() {
    let store = Store::open_in_memory(1).unwrap();
    let first = reading("five_hour", 0.04);
    assert!(store.record_quota("claude-code", &first, QuotaSource::Stream, 10).unwrap());
    assert!(!store.record_quota("claude-code", &first, QuotaSource::Status, 20).unwrap());
    let events = quota_events(&store);
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].actor.as_str(), events[0].card_id, events[0].run_id),
        ("system", None, None)
    );
    assert_eq!(
        events[0].data,
        serde_json::json!({"harness": "claude-code", "name": "five_hour", "used": 0.04,
                           "reset_at": 1000, "status": "allowed", "source": "stream"})
    );
    let windows = store.quota_windows().unwrap();
    assert_eq!(windows.len(), 1);
    assert_eq!((windows[0].used, windows[0].read_at), (Some(0.04), 10));
    assert_eq!(windows[0].source, QuotaSource::Stream);
    assert_eq!(windows[0].label.as_deref(), Some("Five hours"));

    let next = reading("five_hour", 0.2);
    assert!(store.record_quota("claude-code", &next, QuotaSource::Status, 30).unwrap());
    let windows = store.quota_windows().unwrap();
    assert_eq!(windows.len(), 1, "the row is replaced");
    assert_eq!((windows[0].used, windows[0].read_at), (Some(0.2), 30));
    assert_eq!(windows[0].source, QuotaSource::Status);
    assert_eq!(quota_events(&store).len(), 2);

    assert!(store.record_quota("agy", &next, QuotaSource::Status, 40).unwrap());
    let harnesses: Vec<String> =
        store.quota_windows().unwrap().into_iter().map(|w| w.harness).collect();
    assert_eq!(harnesses, ["agy", "claude-code"]);
}

#[test]
fn t03_a_share_outside_its_bounds_is_brought_to_the_nearer_one() {
    let store = Store::open_in_memory(1).unwrap();
    let kept = |name: &str, used: f64| {
        let first = store.record_quota("h", &reading(name, used), QuotaSource::Status, 2).unwrap();
        let again = store.record_quota("h", &reading(name, used), QuotaSource::Status, 3).unwrap();
        assert!(first && !again, "{name}");
        let windows = store.quota_windows().unwrap();
        windows.into_iter().find(|w| w.name == name).unwrap().used
    };
    assert_eq!(kept("over", 1.2), Some(1.0));
    assert_eq!(kept("under", -0.5), Some(0.0));
    assert_eq!(kept("nan", f64::NAN), None);
}

#[test]
fn t10_the_cost_of_a_session_is_the_sum_of_its_ended_runs() {
    let (_home, store, conn) = planted();
    card(&conn, 1, None, None);
    card(&conn, 2, None, None);
    run(&conn, 1, 1, "work", 10, Some(11), Some("s"), Some(0.25));
    run(&conn, 2, 1, "work", 12, Some(13), Some("s"), Some(0.5));
    run(&conn, 3, 1, "work", 14, Some(15), Some("other"), Some(4.0));
    run(&conn, 4, 1, "work", 16, Some(17), Some("free"), None);
    run(&conn, 5, 2, "work", 18, Some(19), Some("s"), Some(8.0));
    run(&conn, 6, 1, "work", 20, None, Some("s"), Some(16.0));
    assert_eq!(store.session_cost(1, "s").unwrap(), Some(0.75));
    assert_eq!(store.session_cost(1, "free").unwrap(), None);
    assert_eq!(store.session_cost(1, "unknown").unwrap(), None);
}

#[test]
fn t11_the_runs_started_in_a_window_and_the_failed_ones_since() {
    let (_home, store, conn) = planted();
    card(&conn, 1, None, None);
    let (from, to) = (1_000, 2_000);
    run(&conn, 1, 1, "work", from - 1, Some(from + 5), None, None);
    run(&conn, 2, 1, "work", from, Some(from + 6), None, None);
    run(&conn, 3, 1, "work", to - 1, Some(to + 5), None, None);
    run(&conn, 4, 1, "work", to, Some(to + 6), None, None);
    run(&conn, 5, 1, "merge", from + 1, Some(from + 2), None, None);
    let ids = |limit| -> Vec<i64> {
        store.runs_started_between(from, to, limit).unwrap().iter().map(|r| r.id).collect()
    };
    assert_eq!(ids(10), [3, 2]);
    assert_eq!(ids(1), [3], "the newest");

    conn.execute_batch(
        "UPDATE runs SET outcome = 'failed', cause = 'blocked' WHERE id IN (1, 2, 3);
         UPDATE runs SET outcome = 'failed', cause = 'harness_limit' WHERE id = 4;",
    )
    .unwrap();
    let failed = |since, limit| -> Vec<i64> {
        store.failed_runs_since(since, limit).unwrap().iter().map(|r| r.id).collect()
    };
    // Run 4 ended last and is not counted: it takes no place under the limit.
    assert_eq!(failed(from + 6, 10), [3, 2]);
    assert_eq!(failed(from + 7, 10), [3]);
    assert_eq!(failed(0, 2), [3, 2]);
}

#[test]
fn t11_performance_facts_reads_what_each_figure_is_defined_on() {
    let (_home, store, conn) = planted();
    let (from, to) = (1_000, 2_000);
    // Merged at the bounds, validated and not merged, validated long ago.
    card(&conn, 1, Some(10), Some(from));
    card(&conn, 2, Some(10), Some(from - 1));
    card(&conn, 3, Some(from + 5), None);
    card(&conn, 4, Some(10), Some(to));
    card(&conn, 5, None, None);
    card(&conn, 6, None, None);
    run(&conn, 1, 1, "work", 10, Some(20), None, None); // of a picked card
    run(&conn, 2, 3, "work", 30, Some(40), None, None); // of a picked card
    run(&conn, 3, 5, "work", 50, Some(60), None, None); // behind the review below
    run(&conn, 4, 5, "review", from, None, None, None); // started in the period, still at work
    run(&conn, 5, 6, "work", from - 1, Some(to), None, None); // neither: out
    run(&conn, 6, 6, "work", 50, Some(from), None, None); // ended at `from`
    run(&conn, 7, 2, "work", 70, Some(80), None, None); // of a card not picked: out
    run(&conn, 8, 2, "work", to - 1, None, None, None); // started a ms before `to`
    for (id, answered_at) in [(1, from - 1), (2, from), (3, to)] {
        conn.execute(
            "INSERT INTO requests (id, card_id, kind, text, asked_by, asked_at, answered_at)
             VALUES (?1, 1, 'decision', 'which?', 'user', 1, ?2)",
            params![id, answered_at],
        )
        .unwrap();
    }

    let facts = store.performance_facts(from, to).unwrap();
    assert!(!facts.truncated);
    assert_eq!(facts.cards.iter().map(|c| c.id).collect::<Vec<_>>(), [3, 1]);
    let mut runs: Vec<i64> = facts.runs.iter().map(|r| r.id).collect();
    runs.sort_unstable();
    assert_eq!(runs, [1, 2, 3, 4, 6, 8]);
    assert_eq!(facts.requests.iter().map(|r| r.id).collect::<Vec<_>>(), [2]);
}

#[test]
fn t11_performance_facts_says_when_a_cap_cut_the_read() {
    let (_home, store, mut conn) = planted();
    let plant = conn.transaction().unwrap();
    for id in 1..=MAX_PERF_CARDS as i64 {
        card(&plant, id, None, Some(100 + id));
    }
    plant.commit().unwrap();
    let facts = store.performance_facts(0, 100_000).unwrap();
    assert_eq!((facts.cards.len(), facts.truncated), (MAX_PERF_CARDS, false));
    card(&conn, MAX_PERF_CARDS as i64 + 1, None, Some(50));
    let facts = store.performance_facts(0, 100_000).unwrap();
    assert_eq!((facts.cards.len(), facts.truncated), (MAX_PERF_CARDS, true));
    assert!(facts.cards.iter().all(|c| c.merged_at != Some(50)), "the newest are kept");

    let (_home, store, mut conn) = planted();
    card(&conn, 1, None, None);
    let plant = conn.transaction().unwrap();
    for id in 1..=MAX_PERF_RUNS as i64 {
        run(&plant, id, 1, "work", 100 + id, Some(100 + id), None, None);
    }
    plant.commit().unwrap();
    let facts = store.performance_facts(0, 100_000).unwrap();
    assert_eq!((facts.runs.len(), facts.truncated), (MAX_PERF_RUNS, false));
    run(&conn, MAX_PERF_RUNS as i64 + 1, 1, "work", 100, Some(100), None, None);
    let facts = store.performance_facts(0, 100_000).unwrap();
    assert_eq!((facts.runs.len(), facts.truncated), (MAX_PERF_RUNS, true));
}

fn append(conn: &Connection, n: std::ops::Range<i64>) {
    let kinds = ["run.started", "run.ended", "runs", "card.moved"];
    for i in n {
        conn.execute(
            "INSERT INTO events (at, actor, kind, project_id, card_id) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                i,
                if i % 3 == 0 { "user" } else { "lead" },
                kinds[(i % 4) as usize],
                1 + i % 5 / 4,
                1 + i % 2
            ],
        )
        .unwrap();
    }
}

#[test]
fn t12_the_journal_is_read_backwards_through_its_filters() {
    let (_home, store, conn) = planted();
    assert_eq!(store.first_event_at().unwrap(), None);
    append(&conn, 0..50);
    assert_eq!(store.first_event_at().unwrap(), Some(0));

    let page = |filter: EventFilter| -> Vec<i64> {
        store.events_page(&filter).unwrap().iter().map(|e| e.at).collect()
    };
    let all = EventFilter { limit: 1000, ..Default::default() };
    let expected =
        |keep: &dyn Fn(i64) -> bool| -> Vec<i64> { (0..50).rev().filter(|i| keep(*i)).collect() };
    assert_eq!(page(all.clone()), expected(&|_| true));
    let kind = |k: &str| EventFilter { kind: Some(k.into()), ..all.clone() };
    assert_eq!(page(kind("run.ended")), expected(&|i| i % 4 == 1));
    assert_eq!(page(kind("run.")), expected(&|i| i % 4 < 2), "`runs` is not of the family");
    assert_eq!(page(kind("runs")), expected(&|i| i % 4 == 2));
    assert_eq!(page(kind("run")), Vec::<i64>::new(), "a kind is whole");
    let card = EventFilter { card: Some(2), ..all.clone() };
    assert_eq!(page(card.clone()), expected(&|i| i % 2 == 1));
    let project = EventFilter { project: Some(2), ..all.clone() };
    assert_eq!(page(project), expected(&|i| i % 5 == 4));
    let actor = EventFilter { actor: Some("user".into()), ..all.clone() };
    assert_eq!(page(actor.clone()), expected(&|i| i % 3 == 0));
    assert_eq!(
        page(EventFilter { kind: Some("run.".into()), ..card }),
        expected(&|i| i % 2 == 1 && i % 4 < 2)
    );
    assert_eq!(
        page(EventFilter { project: Some(2), ..actor }),
        expected(&|i| i % 3 == 0 && i % 5 == 4)
    );

    // Pages of ten, backwards, while the journal grows.
    let (mut before, mut seen) = (None, Vec::new());
    let mut appended = false;
    loop {
        let events =
            store.events_page(&EventFilter { before, limit: 10, ..Default::default() }).unwrap();
        let Some(last) = events.last() else { break };
        assert!(events.len() <= 10);
        before = Some(last.id);
        seen.extend(events.iter().map(|e| e.at));
        if !appended {
            append(&conn, 50..60);
            appended = true;
        }
    }
    assert_eq!(seen, expected(&|_| true), "none twice, none missed");

    append(&conn, 60..1_100);
    assert_eq!(page(EventFilter { limit: 5_000, ..Default::default() }).len(), 1000);
    assert_eq!(page(EventFilter { limit: 0, ..Default::default() }).len(), 0);
}

#[test]
fn checkpoint_folds_the_journal_into_the_one_file() {
    let (home, store, _conn) = planted();
    store.note_system("server.started", serde_json::json!({}), 2).unwrap();
    let path = home.path().join("wzdr.db");
    let wal = home.path().join("wzdr.db-wal");
    assert!(std::fs::metadata(&wal).unwrap().len() > 0, "the write is in the journal before");
    store.checkpoint().unwrap();
    assert_eq!(std::fs::metadata(&wal).map_or(0, |m| m.len()), 0, "the journal is emptied");
    // The one file, copied by hand, holds the project and the event.
    let alone = home.path().join("alone.db");
    std::fs::copy(&path, &alone).unwrap();
    let copy = Connection::open(&alone).unwrap();
    let projects: i64 = copy.query_row("SELECT count(*) FROM projects", [], |r| r.get(0)).unwrap();
    assert_eq!(projects, 1);
}
