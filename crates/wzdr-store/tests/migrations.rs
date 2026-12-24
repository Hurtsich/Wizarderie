//! The schema of a fresh board and the pinned text of its migrations. Tests 3 and 4 are in
//! `src/migrate.rs`: they need a list of migrations of their own.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection;
use sha2::{Digest, Sha256};
use wzdr_core::model::MergeMode;
use wzdr_core::model::{Duty, Settings};
use wzdr_store::{SCHEMA_VERSION, Store};

const KERNEL_SHA256: &str = "4d8517239ad146cc5429723c453dffb70031593693c9dd30548caf4163f99f40";
const DELIVERABLES_SHA256: &str =
    "9d151a9898854c5dde8c80107a26dc3b84bff7f86d804cb7d0206d10665abc96";
const REQUESTS_SHA256: &str = "a691acba0d7723cb6ac08418841ea30380e2f6f3518d3fc01d4e14a191f92916";
const HOME_SHA256: &str = "26768172190bcff03032aa4d19813b65b1a1b0a11eb16d6f2de0ad8475619628";
const PROJECTS_SHA256: &str = "0396d8590f95927b9826ecb536fe3924d2b5c572ceb2f1ffabcdd6f2c49132f8";
const SPECS_SHA256: &str = "b052bc879a42961272848fdb4936b25bbfb6d0804d2301686ae30a53f520efff";
const REPOSITORIES_SHA256: &str =
    "32d047f337de9c9f864dd85fc941c76d57547f36a14931113a994aa90d1409d4";
const OPS_SHA256: &str = "1bf482c5ebc7aaeb506fc3bc20672f109292fb52238cfa313db9463ce07ce7c5";
const PULL_REQUESTS_SHA256: &str =
    "f931e2696f19bc700032d1c01b1a2e069ec3adeb59e74906a0f7281aab18311e";
const RUN_VERIFY_SHA256: &str = "2f935c754ae1e2cf2755ba726fa1d430f2f520e668ade227bfe221e5c8a93017";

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
            "mentions",
            "notes",
            "project_links",
            "project_repos",
            "project_specs",
            "projects",
            "quota_windows",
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
            "events_by_at",
            "events_by_card",
            "events_by_kind",
            "mentions_unread",
            "one_active_run_per_card",
            "one_current_deliverable",
            "one_run_per_instance",
            "requests_open",
            "runs_by_card",
            "runs_by_harness",
            "runs_by_start"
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
        Settings::KEYS.len() - 4,
        "every key but the four that are not seeded"
    );
    assert_eq!(store.settings().unwrap(), Settings::default());

    let lead = store.lead_state().unwrap();
    assert_eq!((lead.harness, lead.session, lead.cursor), (None, None, 0));
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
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
    let text = include_str!("../migrations/0003_requests.sql");
    let sum: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sum, REQUESTS_SHA256, "a merged migration is never edited: add a new one");
    let text = include_str!("../migrations/0004_home.sql");
    let sum: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sum, HOME_SHA256, "a merged migration is never edited: add a new one");
    let text = include_str!("../migrations/0005_projects.sql");
    let sum: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sum, PROJECTS_SHA256, "a merged migration is never edited: add a new one");
    let text = include_str!("../migrations/0006_specs.sql");
    let sum: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sum, SPECS_SHA256, "a merged migration is never edited: add a new one");
    let text = include_str!("../migrations/0007_repositories.sql");
    let sum: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sum, REPOSITORIES_SHA256, "a merged migration is never edited: add a new one");
    let text = include_str!("../migrations/0008_ops.sql");
    let sum: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(sum, OPS_SHA256, "a merged migration is never edited: add a new one");
    let text = include_str!("../migrations/0009_pull_requests.sql");
    assert_eq!(
        sha256(text),
        PULL_REQUESTS_SHA256,
        "a merged migration is never edited: add a new one"
    );
    let text = include_str!("../migrations/0010_run_verify.sql");
    assert_eq!(
        sha256(text),
        RUN_VERIFY_SHA256,
        "a merged migration is never edited: add a new one"
    );
}

#[test]
fn t9_the_schema_s_number_is_the_last_migration_s() {
    // The last entry of the list: what a new database is at.
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("wzdr.db");
    let store = Store::open(&path, &home.path().join("backups"), 1).unwrap();
    let conn = Connection::open(&path).unwrap();
    let applied: Vec<u32> = {
        let mut rows =
            conn.prepare("SELECT version FROM schema_migrations ORDER BY version").unwrap();
        rows.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(applied.last(), Some(&SCHEMA_VERSION));
    assert_eq!(applied, (1..=SCHEMA_VERSION).collect::<Vec<_>>());
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);

    // And the last file of the folder: a migration written and not listed is seen here.
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
    let files = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().file_name());
    let numbers = files.map(|name| name.to_str().unwrap()[..4].parse::<u32>().unwrap());
    assert_eq!(numbers.max(), Some(SCHEMA_VERSION));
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

fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A board as version 2 left it, holding requests of the old shape and a card frozen on one.
fn version_two(path: &std::path::Path) {
    let old = Connection::open(path).unwrap();
    old.execute_batch(
        "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL,
           checksum TEXT NOT NULL, applied_at INTEGER NOT NULL)",
    )
    .unwrap();
    let files = [
        ("kernel", include_str!("../migrations/0001_kernel.sql")),
        ("deliverables", include_str!("../migrations/0002_deliverables.sql")),
    ];
    for (version, (name, sql)) in (1..).zip(files) {
        old.execute_batch(sql).unwrap();
        old.execute(
            "INSERT INTO schema_migrations VALUES (?1, ?2, ?3, 1)",
            rusqlite::params![version, name, sha256(sql)],
        )
        .unwrap();
    }
    old.execute_batch(
        "INSERT INTO projects (slug, name, repo, created_at) VALUES ('p', 'p', '/repo', 1);
         INSERT INTO cards (id, project_id, title, status, position, entry_seq, entered_at,
                            created_by, created_at, updated_at)
           VALUES (1, 1, 'asker', 'in_progress', 1, 1, 1, 'user', 1, 1),
                  (2, 1, 'waiting', 'in_progress', 2, 1, 1, 'user', 1, 1);
         INSERT INTO requests (id, card_id, kind, text, options, asked_by, asked_at, answer,
                               answered_by, answered_at)
           VALUES (1, 1, 'decision', 'which?', '[\"Keep \\\"11\\\" mm\",\"Go to 12\"]', 'worker-1', 2,
                   '{\"options\":[1],\"text\":\"but slowly\"}', 'user', 9),
                  (2, 2, 'trial', 'try it', '[]', 'worker-1', 2, NULL, NULL, NULL);
         UPDATE cards SET frozen_at = 1, frozen_by = 'user', frozen_reason = 'waits',
                          frozen_until_request = 2 WHERE id = 2;",
    )
    .unwrap();
}

#[test]
fn t8_migration_3_gives_requests_their_form_and_keeps_what_was_waiting() {
    let home = tempfile::tempdir().unwrap();
    let (path, backups) = (home.path().join("wzdr.db"), home.path().join("backups"));
    version_two(&path);

    let store = Store::open(&path, &backups, 7).unwrap();

    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let requests = store.requests(None, false).unwrap();
    let (answered, open) = (&requests[0], &requests[1]);
    // The labels became options `o1`, `o2`, in their order, the double quote intact. The trap of
    // the measure: without `json(`, the options come out as one string and this count is 0.
    let options: Vec<(&str, &str)> =
        answered.form.options.iter().map(|o| (o.id.as_str(), o.label.as_str())).collect();
    assert_eq!(options, [("o1", "Keep \"11\" mm"), ("o2", "Go to 12")]);
    assert!(answered.form.options.iter().all(|o| !o.recommended && o.pros.is_empty()));
    // The position became the choice, the text stayed.
    let answer = answered.answer.as_ref().unwrap();
    assert_eq!(answer.choice.as_deref(), Some("o2"));
    assert_eq!(answer.text.as_deref(), Some("but slowly"));
    assert!(answer.values.is_empty());
    // What was answered before is owed nothing; what was open is not applied.
    assert_eq!((answered.applied_by.as_deref(), answered.applied_at), (Some("system"), Some(9)));
    assert_eq!((open.applied_by.as_deref(), open.applied_at), (None, None));
    assert!(open.form.options.is_empty() && open.answer.is_none());
    // The card is still frozen on the open request.
    let frozen = store.card(2).unwrap().frozen.unwrap();
    assert_eq!(frozen.until_request, Some(2));
    assert_eq!(store.card(1).unwrap().gesture_for, None);

    let conn = Connection::open(&path).unwrap();
    let columns: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_info('requests')")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(!columns.contains(&"options".to_owned()), "{columns:?}");
    assert!(columns.contains(&"form".to_owned()));
    let violations: u32 =
        conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    assert_eq!(violations, 0);

    // A copy of the board as it was is written first, and the checksum is the one pinned.
    let backup = Connection::open(backups.join("wzdr-before-0003-7.db")).unwrap();
    let version: u32 =
        backup.query_row("SELECT max(version) FROM schema_migrations", [], |r| r.get(0)).unwrap();
    assert_eq!(version, 2);
    let checksum: String = conn
        .query_row("SELECT checksum FROM schema_migrations WHERE version = 3", [], |r| r.get(0))
        .unwrap();
    assert_eq!(checksum, REQUESTS_SHA256);
}

/// A board as version 3 left it: the board of `version_two`, migrated, then one comment on a card.
fn version_three(path: &std::path::Path) {
    version_two(path);
    let old = Connection::open(path).unwrap();
    let sql = include_str!("../migrations/0003_requests.sql");
    old.execute_batch(sql).unwrap();
    old.execute(
        "INSERT INTO schema_migrations VALUES (3, 'requests', ?1, 1)",
        rusqlite::params![sha256(sql)],
    )
    .unwrap();
    old.execute_batch(
        "INSERT INTO comments (card_id, author, body, created_at) VALUES (1, 'worker-1', 'kept', 5);",
    )
    .unwrap();
}

#[test]
fn t11_migration_4_adds_the_home_tables_to_a_board_with_data_after_a_backup() {
    let home = tempfile::tempdir().unwrap();
    let (path, backups) = (home.path().join("wzdr.db"), home.path().join("backups"));
    version_three(&path);

    let store = Store::open(&path, &backups, 8).unwrap();

    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let conn = Connection::open(&path).unwrap();
    let tables = names(&conn, "table");
    assert!(tables.contains(&"mentions".to_owned()) && tables.contains(&"notes".to_owned()));
    let indexes = names(&conn, "index");
    for index in ["mentions_unread", "events_by_at", "runs_by_start"] {
        assert!(indexes.contains(&index.to_owned()), "{index}: {indexes:?}");
    }
    // What the board held is still there, and the new tables are empty.
    assert_eq!(store.comments(1).unwrap().len(), 1);
    assert!(store.unread_mentions().unwrap().is_empty());
    assert_eq!(store.requests(None, false).unwrap().len(), 2);
    let violations: u32 =
        conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    assert_eq!(violations, 0);

    let backup = Connection::open(backups.join("wzdr-before-0004-8.db")).unwrap();
    let version: u32 =
        backup.query_row("SELECT max(version) FROM schema_migrations", [], |r| r.get(0)).unwrap();
    assert_eq!(version, 3, "the copy is the board before");
    let checksum: String = conn
        .query_row("SELECT checksum FROM schema_migrations WHERE version = 4", [], |r| r.get(0))
        .unwrap();
    assert_eq!(checksum, HOME_SHA256);
}

/// A board as version 4 left it: two projects, two cards, a deliverable.
fn version_four(path: &std::path::Path) {
    version_three(path);
    let old = Connection::open(path).unwrap();
    let sql = include_str!("../migrations/0004_home.sql");
    old.execute_batch(sql).unwrap();
    old.execute(
        "INSERT INTO schema_migrations VALUES (4, 'home', ?1, 1)",
        rusqlite::params![sha256(sql)],
    )
    .unwrap();
    old.execute_batch(
        "INSERT INTO projects (id, slug, name, repo, created_at) VALUES (7, 'q', 'q', '/other', 1);
         INSERT INTO deliverables (project_id, domain, element, file, card_id, delivered_by,
                                   delivered_at)
           VALUES (1, 'guide', 'main', 'guide.txt', 1, 'worker-1', 4);",
    )
    .unwrap();
}

#[test]
fn t12_migration_5_gives_projects_a_description_a_status_and_links() {
    let home = tempfile::tempdir().unwrap();
    let (path, backups) = (home.path().join("wzdr.db"), home.path().join("backups"));
    version_four(&path);

    let store = Store::open(&path, &backups, 9).unwrap();

    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let projects = store.projects().unwrap();
    assert_eq!(
        projects.iter().map(|p| (p.id, p.slug.as_str())).collect::<Vec<_>>(),
        [(1, "p"), (7, "q")]
    );
    for project in &projects {
        assert_eq!(project.status, wzdr_core::model::ProjectStatus::Active);
        assert_eq!((project.description.as_str(), project.spec_version), ("", 0));
        assert!(project.builds_on.is_empty() && project.used_by.is_empty());
    }
    assert_eq!(store.card(1).unwrap().project_id, 1);
    assert_eq!(store.card(2).unwrap().project_id, 1);
    let conn = Connection::open(&path).unwrap();
    let deliverables: u32 =
        conn.query_row("SELECT count(*) FROM deliverables", [], |r| r.get(0)).unwrap();
    assert_eq!(deliverables, 1);
    let violations: u32 =
        conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    assert_eq!(violations, 0);

    let backup = Connection::open(backups.join("wzdr-before-0005-9.db")).unwrap();
    let version: u32 =
        backup.query_row("SELECT max(version) FROM schema_migrations", [], |r| r.get(0)).unwrap();
    assert_eq!(version, 4, "the copy is the board before");
    let checksum: String = conn
        .query_row("SELECT checksum FROM schema_migrations WHERE version = 5", [], |r| r.get(0))
        .unwrap();
    assert_eq!(checksum, PROJECTS_SHA256);

    // A repository is one project's: the table itself refuses a second.
    let second = conn.execute(
        "INSERT INTO projects (slug, name, repo, created_at) VALUES ('r', 'r', '/repo', 1)",
        [],
    );
    assert!(second.is_err(), "a second project on one repository");
}

/// A board as version 6 left it: two projects, two cards.
fn version_six(path: &std::path::Path) {
    version_four(path);
    let old = Connection::open(path).unwrap();
    for (version, name, sql) in [
        (5, "projects", include_str!("../migrations/0005_projects.sql")),
        (6, "specs", include_str!("../migrations/0006_specs.sql")),
    ] {
        old.execute_batch(sql).unwrap();
        old.execute(
            "INSERT INTO schema_migrations VALUES (?1, ?2, ?3, 1)",
            rusqlite::params![version, name, sha256(sql)],
        )
        .unwrap();
    }
}

#[test]
fn t1_migration_7_adds_the_repositories_and_keeps_the_cards_where_they_were() {
    let home = tempfile::tempdir().unwrap();
    let (path, backups) = (home.path().join("wzdr.db"), home.path().join("backups"));
    version_six(&path);

    let store = Store::open(&path, &backups, 10).unwrap();

    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    assert_eq!(store.projects().unwrap().len(), 2);
    for id in [1, 2] {
        assert_eq!(store.card(id).unwrap().repo, None, "card {id}");
    }
    assert!(store.repos("p").unwrap().is_empty());
    let conn = Connection::open(&path).unwrap();
    let violations: u32 =
        conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    assert_eq!(violations, 0);
    let checksum: String = conn
        .query_row("SELECT checksum FROM schema_migrations WHERE version = 7", [], |r| r.get(0))
        .unwrap();
    assert_eq!(checksum, REPOSITORIES_SHA256);
    let backup = Connection::open(backups.join("wzdr-before-0007-10.db")).unwrap();
    let version: u32 =
        backup.query_row("SELECT max(version) FROM schema_migrations", [], |r| r.get(0)).unwrap();
    assert_eq!(version, 6, "the copy is the board before");
    assert_eq!(names(&conn, "trigger"), ["project_repos_one_owner", "projects_one_owner"]);
}

/// A board as version 7 left it: two projects, two cards, two runs.
fn version_seven(path: &std::path::Path) {
    version_six(path);
    let old = Connection::open(path).unwrap();
    let sql = include_str!("../migrations/0007_repositories.sql");
    old.execute_batch(sql).unwrap();
    old.execute(
        "INSERT INTO schema_migrations VALUES (7, 'repositories', ?1, 1)",
        rusqlite::params![sha256(sql)],
    )
    .unwrap();
    old.execute_batch(
        "INSERT INTO runs (card_id, kind, role, instance, harness, entry_seq, started_at, ended_at,
                           outcome, cause, cost_usd)
           VALUES (1, 'work', 'worker', 1, 'claude-code', 1, 5, 6, 'succeeded', 'delivered', 0.5),
                  (2, 'work', 'worker', 1, 'claude-code', 1, 7, NULL, NULL, NULL, NULL);",
    )
    .unwrap();
}

#[test]
fn t01_migration_8_adds_the_quota_windows_and_keeps_every_row() {
    let home = tempfile::tempdir().unwrap();
    let (path, backups) = (home.path().join("wzdr.db"), home.path().join("backups"));
    version_seven(&path);
    let count = |conn: &Connection, table: &str| -> u32 {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
    };
    let tables = ["projects", "cards", "runs", "requests", "comments", "deliverables"];
    let before: Vec<u32> = {
        let conn = Connection::open(&path).unwrap();
        tables.iter().map(|t| count(&conn, t)).collect()
    };
    assert_eq!(before[..3], [2, 2, 2], "the board to migrate holds something");

    let store = Store::open(&path, &backups, 11).unwrap();

    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let conn = Connection::open(&path).unwrap();
    assert_eq!(tables.map(|t| count(&conn, t)).to_vec(), before);
    assert_eq!(count(&conn, "quota_windows"), 0);
    let checksum: String = conn
        .query_row("SELECT checksum FROM schema_migrations WHERE version = 8", [], |r| r.get(0))
        .unwrap();
    assert_eq!(checksum, OPS_SHA256);
    let backup = Connection::open(backups.join("wzdr-before-0008-11.db")).unwrap();
    let version: u32 =
        backup.query_row("SELECT max(version) FROM schema_migrations", [], |r| r.get(0)).unwrap();
    assert_eq!(version, 7, "the copy is the board before");
    assert!(!names(&backup, "table").contains(&"quota_windows".to_owned()));
}

#[test]
fn t01_migration_9_leaves_every_project_local_and_no_card_with_a_pull_request() {
    let home = tempfile::tempdir().unwrap();
    let (path, backups) = (home.path().join("wzdr.db"), home.path().join("backups"));
    version_seven(&path);
    let old = Connection::open(&path).unwrap();
    let sql = include_str!("../migrations/0008_ops.sql");
    old.execute_batch(sql).unwrap();
    old.execute(
        "INSERT INTO schema_migrations VALUES (8, 'ops', ?1, 1)",
        rusqlite::params![sha256(sql)],
    )
    .unwrap();
    let tables = names(&old, "table");
    drop(old);

    let store = Store::open(&path, &backups, 12).unwrap();

    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let projects = store.projects().unwrap();
    assert_eq!(projects.len(), 2);
    assert!(projects.iter().all(|p| p.merge_mode == MergeMode::Local));
    for id in [1, 2] {
        assert_eq!(store.card(id).unwrap().pull_request, None, "card {id}");
    }
    assert_eq!(names(&Connection::open(&path).unwrap(), "table"), tables);
}

/// A board as version 9 left it: the board of `version_seven`, its quota windows and its pull
/// requests' columns, holding the two runs of `version_seven`.
fn version_nine(path: &std::path::Path) {
    version_seven(path);
    let old = Connection::open(path).unwrap();
    for (version, name, sql) in [
        (8, "ops", include_str!("../migrations/0008_ops.sql")),
        (9, "pull_requests", include_str!("../migrations/0009_pull_requests.sql")),
    ] {
        old.execute_batch(sql).unwrap();
        old.execute(
            "INSERT INTO schema_migrations VALUES (?1, ?2, ?3, 1)",
            rusqlite::params![version, name, sha256(sql)],
        )
        .unwrap();
    }
}

#[test]
fn t02_migration_10_adds_the_check_facts_and_keeps_every_run() {
    let home = tempfile::tempdir().unwrap();
    let (path, backups) = (home.path().join("wzdr.db"), home.path().join("backups"));
    version_nine(&path);

    let store = Store::open(&path, &backups, 13).unwrap();

    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    let conn = Connection::open(&path).unwrap();
    let columns: Vec<String> = conn
        .prepare("SELECT name FROM pragma_table_info('runs')")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(columns.contains(&"verify".to_owned()), "{columns:?}");
    let violations: u32 =
        conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    assert_eq!(violations, 0);
    // The two runs of the old board are still there, and no old run carries check facts.
    let runs = store.runs(None, false).unwrap();
    assert_eq!(runs.len(), 2, "the board to migrate holds its runs");
    assert!(runs.iter().all(|run| run.verify.is_none()));
    let checksum: String = conn
        .query_row("SELECT checksum FROM schema_migrations WHERE version = 10", [], |r| r.get(0))
        .unwrap();
    assert_eq!(checksum, RUN_VERIFY_SHA256);
    let backup = Connection::open(backups.join("wzdr-before-0010-13.db")).unwrap();
    let version: u32 =
        backup.query_row("SELECT max(version) FROM schema_migrations", [], |r| r.get(0)).unwrap();
    assert_eq!(version, 9, "the copy is the board before");
}
