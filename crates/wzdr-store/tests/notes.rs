//! The user's notepad (plan §10.2).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::model::{Actor, NewProject, RunKind, Status};
use wzdr_store::Store;

const USER: Actor = Actor::Human;

fn board() -> Store {
    let store = Store::open_in_memory(1).unwrap();
    let project = NewProject {
        slug: "demo".into(),
        name: "Demo".into(),
        repo: "/srv/demo".into(),
        main_branch: None,
        verify_cmd: None,
    };
    store.create_project(&USER, &project, 1).unwrap();
    store
}

fn agent() -> Actor {
    Actor::Agent {
        role: "worker".into(),
        instance: 1,
        run: 1,
        card: 1,
        kind: RunKind::Work,
        harness: "claude-code".into(),
    }
}

#[test]
fn t9_a_note_is_added_listed_and_promoted_to_a_card() {
    let store = board();
    let text = "Rename the flag\nit confuses everybody, SECRET-WORDS included";
    let note = store.add_note(&USER, text, 10).unwrap();
    store.add_note(&Actor::Lead, "second", 11).unwrap();
    let listed = store.notes(&USER, true).unwrap();
    assert_eq!(listed.iter().map(|n| n.created_by.as_str()).collect::<Vec<_>>(), ["lead", "user"]);

    let card = store.promote_note(&USER, note.id, "demo", None, 12).unwrap();
    assert_eq!((card.status, card.title.as_str()), (Status::Backlog, "Rename the flag"));
    assert_eq!((card.description.as_str(), card.created_by.as_str()), (text, "user"));
    let closed = store.notes(&USER, false).unwrap().into_iter().find(|n| n.id == note.id).unwrap();
    assert_eq!((closed.card_id, closed.closed_at), (Some(card.id), Some(12)));
    assert_eq!(store.notes(&USER, true).unwrap().len(), 1, "a closed note is not open");

    // The card's own creation is journaled, and no event holds the note's text.
    let events = store.events_after(0, 1000).unwrap();
    let kinds: Vec<_> = events.iter().map(|e| e.kind.as_str()).collect();
    assert!(kinds.windows(2).any(|w| w == ["card.created", "note.promoted"]), "{kinds:?}");
    let promoted = events.iter().find(|e| e.kind == "note.promoted").unwrap();
    assert_eq!(promoted.data, serde_json::json!({"id": note.id, "card": card.id}));
    for event in &events {
        let said = event.data.to_string();
        assert!(!said.contains("SECRET-WORDS"), "{}: {said}", event.kind);
    }
    // A title given wins; the default is cut at 120 characters.
    let long = store.add_note(&USER, &"é".repeat(300), 13).unwrap();
    let card = store.promote_note(&Actor::Lead, long.id, "demo", None, 14).unwrap();
    assert_eq!((card.title.chars().count(), card.created_by.as_str()), (120, "lead"));
    let other = store.add_note(&USER, "something", 15).unwrap();
    let card = store.promote_note(&USER, other.id, "demo", Some("  A title "), 16).unwrap();
    assert_eq!(card.title, "A title");
}

#[test]
fn t9_a_closed_note_is_refused_twice_and_an_agent_everywhere() {
    let store = board();
    let note = store.add_note(&USER, "once", 10).unwrap();
    store.promote_note(&USER, note.id, "demo", None, 11).unwrap();
    assert_eq!(store.promote_note(&USER, note.id, "demo", None, 12).unwrap_err().status(), 409);
    assert_eq!(store.discard_note(&USER, note.id, 12).unwrap_err().status(), 409);
    assert_eq!(store.promote_note(&USER, 99, "demo", None, 12).unwrap_err().status(), 404);
    // A refused promotion (unknown project) leaves the note open.
    let open = store.add_note(&USER, "still open", 13).unwrap();
    assert_eq!(store.promote_note(&USER, open.id, "nowhere", None, 14).unwrap_err().status(), 404);
    assert_eq!(store.notes(&USER, true).unwrap().len(), 1);
    let discarded = store.discard_note(&USER, open.id, 15).unwrap();
    assert_eq!(discarded.closed_at, Some(15));
    assert_eq!(discarded.card_id, None);

    let status = |r: Result<_, wzdr_core::error::Error>| r.map(|_: ()| ()).unwrap_err().status();
    assert_eq!(status(store.add_note(&agent(), "x", 1).map(drop)), 403);
    assert_eq!(status(store.notes(&agent(), false).map(drop)), 403);
    assert_eq!(status(store.promote_note(&agent(), 1, "demo", None, 1).map(drop)), 403);
    assert_eq!(status(store.discard_note(&agent(), 1, 1).map(drop)), 403);
    assert_eq!(store.add_note(&USER, " ", 1).unwrap_err().status(), 400);
}
