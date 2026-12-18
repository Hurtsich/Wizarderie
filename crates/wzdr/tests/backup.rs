//! `wzdr backup` and `wzdr restore` (plan of I4, §12.5): a copy of the board made by hand, and the way
//! back to one. Tests 7 and 8 of card C44.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::path::{Path, PathBuf};

use serde_json::Value;
use support::{Rig, wait};
use wzdr_store::SCHEMA_VERSION;

fn card(rig: &Rig, title: &str) -> i64 {
    rig.run(&["--json", "card", "create", title]).json()["id"].as_i64().unwrap()
}

/// The titles of the cards a database file holds, read without the server; none when the file holds
/// no board.
fn titles(database: &Path) -> Vec<String> {
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY;
    let conn = rusqlite::Connection::open_with_flags(database, flags).unwrap();
    let Ok(mut rows) = conn.prepare("SELECT title FROM cards ORDER BY id") else {
        return Vec::new();
    };
    rows.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
}

fn schema(database: &Path) -> u32 {
    let conn = rusqlite::Connection::open(database).unwrap();
    conn.query_row("SELECT max(version) FROM schema_migrations", [], |row| row.get(0)).unwrap()
}

/// The files of the backups' folder whose name starts so.
fn kept(rig: &Rig, start: &str) -> Vec<PathBuf> {
    let Ok(folder) = std::fs::read_dir(rig.home.join("backups")) else { return Vec::new() };
    let mut files: Vec<PathBuf> = folder
        .map(|file| file.unwrap().path())
        .filter(|path| path.file_name().unwrap().to_string_lossy().starts_with(start))
        .collect();
    files.sort();
    files
}

fn stop(rig: &mut Rig) {
    rig.run(&["stop"]).ok();
    let ended = wait("the server's end", || rig.server_mut().try_wait().unwrap());
    assert!(ended.success(), "{ended}");
}

/// The server dies as a machine that loses power leaves it: nothing is folded into the database.
fn kill(rig: &mut Rig) {
    rig.server_mut().kill().unwrap();
    rig.server_mut().wait().unwrap();
}

/// The journal without the starts of the server.
fn journal(rig: &Rig) -> Vec<String> {
    rig.journal().into_iter().filter(|kind| !kind.starts_with("server.")).collect()
}

// 7 — `wzdr backup`, with a server running and with none.
#[test]
fn t07_a_backup_is_a_copy_whether_a_server_runs_or_not() {
    let mut rig = Rig::with_project();
    let id = card(&rig, "kept in the copy");
    let database = rig.home.join("wzdr.db");
    let (board, told) = (rig.card(id), rig.journal());

    // With a server running: a file that opens, holds the cards and the schema's number, and is not
    // the database's own.
    let printed = rig.run(&["backup"]).ok();
    let first = PathBuf::from(printed.trim_end());
    assert_eq!(kept(&rig, "wzdr-manual-"), std::slice::from_ref(&first));
    assert!(first.to_string_lossy().ends_with(".db") && first != database, "{printed}");
    assert_eq!(titles(&first), ["kept in the copy"]);
    assert_eq!(schema(&first), SCHEMA_VERSION);
    // The board is unchanged, and the journal gained nothing.
    assert_eq!((rig.card(id), rig.journal()), (board.clone(), told.clone()));
    // `--json` names the file.
    let named = rig.run(&["--json", "backup"]).json();
    let second = PathBuf::from(named["path"].as_str().unwrap());
    assert_eq!(kept(&rig, "wzdr-manual-"), [first.clone(), second.clone()]);

    // With none: the same, and the database's own file is not touched — nothing is migrated, nothing
    // is started.
    stop(&mut rig);
    let bytes = std::fs::read(&database).unwrap();
    let printed = rig.run(&["backup"]).ok();
    let third = PathBuf::from(printed.trim_end());
    assert_eq!(kept(&rig, "wzdr-manual-"), [first, second, third.clone()]);
    assert_eq!(titles(&third), ["kept in the copy"]);
    assert_eq!(schema(&third), SCHEMA_VERSION);
    assert!(std::fs::read(&database).unwrap() == bytes, "the database's own file changed");
    assert!(!rig.home.join("server.json").exists());
    rig.serve();
    assert_eq!((rig.card(id), journal(&rig)), (board, journal_of(&told)));
}

fn journal_of(kinds: &[String]) -> Vec<String> {
    kinds.iter().filter(|kind| !kind.starts_with("server.")).cloned().collect()
}

// 7, its refusal — a home no server ever started in has no board to copy.
#[test]
fn t07_a_home_without_a_board_has_nothing_to_back_up() {
    let rig = Rig::bare();
    let refused = rig.run(&["backup"]);
    assert_eq!((refused.code, refused.out.as_str()), (1, ""), "{}", refused.err);
    assert!(refused.err.contains("there is no board in"), "{}", refused.err);
    assert!(!rig.home.join("backups").exists());
}

// 8 — `wzdr restore`: refused while a server runs; with none, the board is the file's, and the one
// it replaced is kept whole.
#[test]
fn t08_a_restore_puts_a_backup_in_place_and_keeps_the_board_it_replaces() {
    let mut rig = Rig::with_project();
    let database = rig.home.join("wzdr.db");
    card(&rig, "in the backup");
    let backup = rig.run(&["backup"]).ok();
    let backup = backup.trim_end();
    let after = card(&rig, "written after the backup");

    // With a server running: refused, exit 1, nothing changed.
    let refused = rig.run(&["restore", backup]);
    assert_eq!((refused.code, refused.out.as_str()), (1, ""), "{}", refused.err);
    assert!(
        refused.err.contains("a server is running") && refused.err.contains("wzdr stop"),
        "{}",
        refused.err
    );
    assert_eq!(rig.card(after)["title"], "written after the backup");
    assert!(kept(&rig, "wzdr-before-restore-").is_empty());

    // The server is killed: the card written last is in the write-ahead file, not in the database's
    // own file. A copy of that file alone would lose it.
    card(&rig, "written last before the stop");
    kill(&mut rig);
    let alone = rig.root.join("alone.db");
    std::fs::copy(&database, &alone).unwrap();
    assert!(!titles(&alone).contains(&"written last before the stop".to_owned()));
    assert!(std::fs::metadata(rig.home.join("wzdr.db-wal")).unwrap().len() > 0);

    let said = rig.run(&["restore", backup]).ok();
    // The database is the file's, and nothing of the board it replaced is left beside it.
    assert_eq!(titles(&database), ["in the backup"]);
    for beside in ["wzdr.db-wal", "wzdr.db-shm", "wzdr.db.restore"] {
        let left = std::fs::metadata(rig.home.join(beside)).map(|file| file.len()).unwrap_or(0);
        assert_eq!(left, 0, "{beside}");
    }
    // The one it replaced is kept under its name, with the card written last before the stop in it.
    let before = kept(&rig, "wzdr-before-restore-");
    assert_eq!(before.len(), 1, "{before:?}");
    assert_eq!(
        titles(&before[0]),
        ["in the backup", "written after the backup", "written last before the stop"]
    );
    assert!(said.contains(before[0].to_str().unwrap()), "{said}");
    // The backup it was made from is still there.
    assert_eq!(titles(Path::new(backup)), ["in the backup"]);

    // And the server starts on the restored one.
    rig.serve();
    let cards = rig.get("/api/cards");
    let read: Vec<&Value> = cards.as_array().unwrap().iter().map(|card| &card["title"]).collect();
    assert_eq!(read, ["in the backup"]);
    assert_eq!(rig.get("/api/health")["schema"], SCHEMA_VERSION);
}

// 8, its refusals — what is no backup changes nothing.
#[test]
fn t08_a_restore_refuses_what_is_no_backup() {
    let mut rig = Rig::with_project();
    let database = rig.home.join("wzdr.db");
    card(&rig, "stays where it is");
    stop(&mut rig);
    let bytes = std::fs::read(&database).unwrap();
    let words = rig.root.join("words.txt");
    std::fs::write(&words, "not a database, and long enough to hold a header\n").unwrap();
    let empty = rig.root.join("empty.db");
    std::fs::write(&empty, "").unwrap();
    let missing = rig.root.join("missing.db");
    // A database cut short: SQLite itself would read it as an empty one.
    let cut = rig.root.join("cut.db");
    std::fs::write(&cut, &bytes[..300]).unwrap();

    let cases = [
        (words.as_path(), "is not a database"),
        (empty.as_path(), "is not a database"),
        (cut.as_path(), "is not a database"),
        (missing.as_path(), "cannot read"),
        (database.as_path(), "the board's own database"),
    ];
    for (file, reason) in cases {
        let refused = rig.run(&["restore", file.to_str().unwrap()]);
        assert_eq!((refused.code, refused.out.as_str()), (1, ""), "{}", refused.err);
        assert!(refused.err.contains(reason), "{}: {}", file.display(), refused.err);
        assert!(std::fs::read(&database).unwrap() == bytes, "{} changed the board", file.display());
        assert!(kept(&rig, "wzdr-before-restore-").is_empty());
        assert!(!rig.home.join("wzdr.db.restore").exists());
    }
    // The lock was given back each time: the server starts.
    rig.serve();
    assert_eq!(rig.get("/api/cards").as_array().unwrap().len(), 1);
}

// 8, the board nobody can read — the one a restore is most needed on — is kept as its files.
#[test]
fn t08_a_board_that_cannot_be_read_is_replaced_all_the_same() {
    let mut rig = Rig::with_project();
    let database = rig.home.join("wzdr.db");
    card(&rig, "in the backup");
    let backup = rig.run(&["backup"]).ok();
    stop(&mut rig);
    // It starts as a database does, and holds two pages of nothing a database holds. The write-ahead
    // file goes too: it holds every page since the board was made, and SQLite reads the board from it.
    let mut broken = b"SQLite format 3\0".to_vec();
    broken.resize(8192, 0xff);
    std::fs::write(&database, &broken).unwrap();
    for beside in ["wzdr.db-wal", "wzdr.db-shm"] {
        let _ = std::fs::remove_file(rig.home.join(beside));
    }

    let said = rig.run(&["restore", backup.trim_end()]).ok();
    let before = kept(&rig, "wzdr-before-restore-");
    assert_eq!(before.len(), 1, "{before:?}");
    assert!(std::fs::read(&before[0]).unwrap() == broken, "the file is not kept as it was");
    assert!(said.contains("could not be read"), "{said}");
    assert_eq!(titles(&database), ["in the backup"]);
    rig.serve();
    assert_eq!(rig.get("/api/cards").as_array().unwrap().len(), 1);
}
