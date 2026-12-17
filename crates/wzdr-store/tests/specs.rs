//! A project's specification: versions, the stale base, the event (plan I3 §8).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::error::Error;
use wzdr_core::model::{Actor, NewProject, NewSpec};
use wzdr_store::Store;

const USER: Actor = Actor::Human;

fn store() -> Store {
    let store = Store::open_in_memory(1).unwrap();
    let new = NewProject {
        slug: "demo".into(),
        name: "Demo".into(),
        repo: "/srv/demo".into(),
        main_branch: None,
        verify_cmd: None,
    };
    store.create_project(&USER, &new, 10).unwrap();
    store
}

fn new(text: &str, base: u32, note: &str) -> NewSpec {
    NewSpec { text: text.into(), base_version: base, note: note.into() }
}

fn events(store: &Store) -> Vec<(String, serde_json::Value)> {
    store
        .events_after(0, 100)
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == "project.spec_revised")
        .map(|e| (e.actor, e.data))
        .collect()
}

#[test]
fn t02_versions_are_numbered_from_one_and_listed_newest_first() {
    let s = store();
    let none = s.spec("demo").unwrap();
    assert_eq!((none.version, none.text.as_str(), none.created_at), (0, "", 10));

    let first = s.save_spec(&USER, "demo", &new("one", 0, "first"), 20).unwrap();
    assert_eq!((first.version, first.text.as_str(), first.author.as_str()), (1, "one", "user"));
    let second = s.save_spec(&Actor::Lead, "demo", &new("two", 1, ""), 30).unwrap();
    assert_eq!((second.version, second.author.as_str()), (2, "lead"));

    let history = s.spec_versions("demo").unwrap();
    let numbers: Vec<u32> = history.iter().map(|v| v.version).collect();
    assert_eq!(numbers, [2, 1]);
    assert_eq!(history[1].note, "first");
    assert_eq!(s.spec_at("demo", 1).unwrap().text, "one");
    assert_eq!(s.spec("demo").unwrap().text, "two");
    assert_eq!(s.project("demo").unwrap().spec_version, 2);

    assert!(matches!(s.spec_at("demo", 3), Err(Error::NotFound(_))));
    assert!(matches!(s.spec_at("demo", 0), Err(Error::NotFound(_))));
    assert!(matches!(s.spec("nope"), Err(Error::NotFound(_))));
}

#[test]
fn t03_a_stale_base_writes_no_row_and_no_event() {
    let s = store();
    s.save_spec(&USER, "demo", &new("one", 0, ""), 20).unwrap();
    s.save_spec(&USER, "demo", &new("two", 1, ""), 30).unwrap();
    let before = (events(&s).len(), s.spec_versions("demo").unwrap().len());
    // The second of two writers, both from version 1.
    let refused = s.save_spec(&Actor::Lead, "demo", &new("other", 1, ""), 40);
    assert!(matches!(refused, Err(Error::Conflict(_))), "{refused:?}");
    assert_eq!((events(&s).len(), s.spec_versions("demo").unwrap().len()), before);
    assert_eq!(s.spec("demo").unwrap().text, "two");
}

#[test]
fn t04_an_equal_text_writes_nothing() {
    let s = store();
    let first = s.save_spec(&USER, "demo", &new("one", 0, ""), 20).unwrap();
    let count = events(&s).len();
    for text in ["one", "one   ", "one\n\n"] {
        let again = s.save_spec(&USER, "demo", &new(text, 1, "again"), 30).unwrap();
        assert_eq!(again, first);
    }
    assert_eq!(events(&s).len(), count);
    assert_eq!(s.spec_versions("demo").unwrap().len(), 1);
}

#[test]
fn t05_the_event_holds_the_version_and_the_note_never_the_text() {
    let s = store();
    s.save_spec(&USER, "demo", &new("the secret words of the text", 0, "first draft"), 20).unwrap();
    let all = events(&s);
    assert_eq!(all.len(), 1);
    let (actor, data) = &all[0];
    assert_eq!(actor, "user");
    assert_eq!(data, &serde_json::json!({"slug": "demo", "version": 1, "note": "first draft"}));
    assert!(!data.to_string().contains("secret"));
}

#[test]
fn an_agent_and_an_archived_project_save_nothing() {
    let s = store();
    let agent = Actor::Agent {
        role: "worker".into(),
        instance: 1,
        run: 1,
        card: 1,
        kind: wzdr_core::model::RunKind::Work,
        harness: "claude-code".into(),
    };
    assert!(matches!(s.save_spec(&agent, "demo", &new("x", 0, ""), 20), Err(Error::Forbidden(_))));
    s.archive_project(&USER, "demo", 30).unwrap();
    assert!(matches!(s.save_spec(&USER, "demo", &new("x", 0, ""), 40), Err(Error::Conflict(_))));
}
