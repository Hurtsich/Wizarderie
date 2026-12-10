//! `docs/data-model.md` names every table and every kind of event, and no other.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use rusqlite::Connection;
use wzdr_store::{EVENT_KINDS, Store};

const PAGE: &str = include_str!("../../../docs/data-model.md");

/// The first backticked word of each line of a section that starts with `prefix`.
fn named(section: &str, prefix: &str) -> BTreeSet<String> {
    let body = PAGE.split_once(&format!("\n## {section}\n")).expect("the section").1;
    body.split("\n## ")
        .next()
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix(prefix)?.split('`').next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn t19_the_page_names_every_table() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("wzdr.db");
    Store::open(&path, &home.path().join("backups"), 1).unwrap();
    let conn = Connection::open(&path).unwrap();
    let mut statement = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap();
    let tables: BTreeSet<String> =
        statement.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect();

    assert_eq!(named("Tables", "### `"), tables);
}

#[test]
fn t19_the_page_names_every_kind_of_event() {
    let kinds: BTreeSet<String> = EVENT_KINDS.iter().map(ToString::to_string).collect();
    assert_eq!(named("Events", "| `"), kinds);
}
