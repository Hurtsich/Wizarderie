#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The inbox of a run (plan §10.2, tests 1 to 3 of C30).

use std::os::unix::fs::PermissionsExt as _;
use std::sync::{Arc, Barrier};

use wzdr_harness::steer::{HEADER, append, block, drain};

fn inbox() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("steer")).unwrap();
    let path = dir.path().join("steer/inbox");
    (dir, path)
}

#[test]
fn t01_two_appends_then_a_drain_give_both_in_order_and_leave_an_empty_file() {
    let (_dir, path) = inbox();
    append(&path, "first").unwrap();
    append(&path, "second \"quoted\"\nover two lines").unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(drain(&path).unwrap(), ["first", "second \"quoted\"\nover two lines"]);
    let left = std::fs::metadata(&path).unwrap();
    assert_eq!((left.len(), left.permissions().mode() & 0o777), (0, 0o600));
    assert!(drain(&path).unwrap().is_empty());

    // Nothing to take, and no file made out of nothing, and no error.
    let (_other, absent) = inbox();
    assert!(drain(&absent).unwrap().is_empty());
    assert!(!absent.exists());
    // Nothing else is left in the folder.
    assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
}

#[test]
fn t02_a_line_after_a_drain_is_the_next_ones_and_two_drains_share_what_there_is() {
    let (_dir, path) = inbox();
    append(&path, "one").unwrap();
    assert_eq!(drain(&path).unwrap(), ["one"]);
    append(&path, "two").unwrap();
    assert_eq!(drain(&path).unwrap(), ["two"]);

    // Two drains at once, many times: between them each message is returned once, none lost. A drain
    // that read then truncated would return a line to both, or drop one appended between its two steps.
    for round in 0..300 {
        let path = Arc::new(path.clone());
        let sent: Vec<String> = (0..20).map(|n| format!("r{round}m{n}")).collect();
        for text in &sent[..10] {
            append(&path, text).unwrap();
        }
        let barrier = Arc::new(Barrier::new(3));
        let writer = {
            let (path, barrier, rest) = (path.clone(), barrier.clone(), sent[10..].to_vec());
            std::thread::spawn(move || {
                barrier.wait();
                for text in rest {
                    append(&path, &text).unwrap();
                }
            })
        };
        let drains: Vec<_> = (0..2)
            .map(|_| {
                let (path, barrier) = (path.clone(), barrier.clone());
                std::thread::spawn(move || {
                    barrier.wait();
                    drain(&path).unwrap()
                })
            })
            .collect();
        writer.join().unwrap();
        let mut seen: Vec<String> = Vec::new();
        for thread in drains {
            seen.extend(thread.join().unwrap());
        }
        seen.extend(drain(&path).unwrap());
        seen.sort();
        let mut expected = sent.clone();
        expected.sort();
        assert_eq!(seen, expected, "round {round}: a message was taken twice or lost");
    }
}

#[test]
fn t03_a_block_is_the_header_then_the_messages_a_blank_line_apart() {
    assert_eq!(block(&[]), "");
    assert_eq!(block(&["a".to_owned()]), format!("{HEADER}\na"));
    assert_eq!(block(&["a".to_owned(), "b".to_owned()]), format!("{HEADER}\na\n\nb"));
}
