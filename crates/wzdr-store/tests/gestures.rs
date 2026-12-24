//! Gestures: what only a human can do, asked as a card (plan I2 §8).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, CardId, EndCause, NewCard, NewGesture, NewProject, Priority, RunKind, Status, Usage,
};
use wzdr_core::snapshot::Launch;
use wzdr_store::{CardFilter, RunEnding, Store};

const USER: Actor = Actor::Human;

fn board() -> (Store, CardId) {
    let store = Store::open_in_memory(1).unwrap();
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
        status: Some(Status::InProgress),
        priority: Some(Priority::High),
        assignee: Some("worker".into()),
        reviewer: Some("qc".into()),
        parent_id: None,
        proposal: false,
    };
    let card = store.create_card(&USER, &new, 2).unwrap().id;
    (store, card)
}

fn gesture(freeze: bool) -> NewGesture {
    NewGesture {
        title: "Install the library".into(),
        description: "apt install libfoo".into(),
        freeze,
    }
}

fn kinds_since(store: &Store, from: i64) -> Vec<String> {
    store.events_after(from, 1000).unwrap().into_iter().map(|e| e.kind).collect()
}

#[test]
fn t11_a_frozen_gesture_is_a_todo_card_of_the_user_and_freezes_its_asker() {
    let (store, asker) = board();
    let before = store.last_event_id().unwrap();
    let gesture = store.ask_gesture(&Actor::Lead, asker, &gesture(true), 3).unwrap();

    let asker_card = store.card(asker).unwrap();
    assert_eq!(gesture.project_id, asker_card.project_id);
    assert_eq!(gesture.status, Status::Todo);
    assert_eq!(gesture.assignee.as_deref(), Some("user"));
    assert_eq!((gesture.reviewer, gesture.parent_id), (None, None));
    assert_eq!(gesture.gesture_for, Some(asker));
    assert_eq!(gesture.priority, Priority::High, "the asker's priority");
    assert_eq!(gesture.created_by, "lead");
    assert_eq!(gesture.description, "apt install libfoo");
    let waiting = asker_card.frozen.unwrap();
    assert_eq!(waiting.until_cards, [gesture.id]);
    assert_eq!(waiting.reason, "Install the library");

    let events = store.events_after(before, 100).unwrap();
    let kinds: Vec<_> = events.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["card.created", "card.frozen"]);
    assert_eq!(events[0].data["gesture_for"], asker);
    assert_eq!(events[0].card_id, Some(gesture.id));
    assert_eq!(events[1].card_id, Some(asker));
    // It is the user's: their board holds it.
    let mine = CardFilter { holder: Some("user".into()), ..Default::default() };
    assert!(store.cards(&mine).unwrap().iter().any(|c| c.id == gesture.id));
}

#[test]
fn a_gesture_without_freeze_leaves_its_asker_free() {
    let (store, asker) = board();
    store.ask_gesture(&USER, asker, &gesture(false), 3).unwrap();
    assert!(store.card(asker).unwrap().frozen.is_none());
}

#[test]
fn t11_the_askers_validation_is_not_held_by_its_gesture() {
    let (store, asker) = board();
    store.move_card(&USER, asker, Status::Review, None, None, 3).unwrap();
    store.ask_gesture(&USER, asker, &gesture(false), 4).unwrap();
    store.move_card(&USER, asker, Status::Done, None, Some("abc"), 5).unwrap();
    assert_eq!(store.card(asker).unwrap().status, Status::Done);
}

#[test]
fn t12_the_user_closing_a_gesture_thaws_its_asker_without_a_merge() {
    let (store, asker) = board();
    let gesture = store.ask_gesture(&USER, asker, &gesture(true), 3).unwrap();
    let entries = store.card(asker).unwrap().entry_seq;
    let before = store.last_event_id().unwrap();

    // The lead cannot close it: it was never approved in review.
    let refused = store.move_card(&Actor::Lead, gesture.id, Status::Done, None, None, 4);
    assert!(matches!(refused, Err(Error::Conflict(_)) | Err(Error::Forbidden(_))), "{refused:?}");
    assert!(store.card(asker).unwrap().frozen.is_some());
    assert_eq!(store.last_event_id().unwrap(), before);

    store.move_card(&USER, gesture.id, Status::Done, None, None, 5).unwrap();
    let after = store.card(asker).unwrap();
    assert!(after.frozen.is_none(), "thawed in that call");
    assert_eq!(after.entry_seq, entries + 1, "the gesture done is news: a new entry");
    assert_eq!(kinds_since(&store, before), ["card.validated", "card.unfrozen"]);
    let thaw = store.events_after(before, 100).unwrap().pop().unwrap();
    assert_eq!((thaw.actor.as_str(), thaw.card_id), ("system", Some(asker)));
}

#[test]
fn t12_a_card_that_is_not_a_gesture_thaws_its_waiter_only_when_merged() {
    let (store, asker) = board();
    let new = NewCard {
        project: "demo".into(),
        title: "Other".into(),
        description: String::new(),
        status: Some(Status::Review),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    let other = store.create_card(&USER, &new, 3).unwrap().id;
    let waiting = wzdr_core::model::NewFreeze {
        reason: "waits".into(),
        until_cards: vec![other],
        until_request: None,
    };
    store.freeze_card(&USER, asker, &waiting, 4).unwrap();
    store.move_card(&USER, other, Status::Done, None, Some("abc"), 5).unwrap();
    assert!(store.card(asker).unwrap().frozen.is_some(), "validated is not merged");

    let launch = Launch {
        card: other,
        kind: RunKind::Merge,
        role: None,
        instance: None,
        harness: None,
        entry_seq: store.card(other).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    let run = store.claim_run(&launch, 6).unwrap().run.id;
    store.mark_merged(run, other, "abc", &["a.txt".into()], 7).unwrap();
    assert!(store.card(asker).unwrap().frozen.is_none(), "merged: thawed");
}

#[test]
fn t23_a_gesture_and_its_freeze_outlive_the_run_that_asked_whatever_its_end() {
    for cause in [EndCause::Asked, EndCause::HarnessError, EndCause::ByHuman] {
        let (store, card) = board();
        store.move_card(&USER, card, Status::Todo, None, None, 3).unwrap();
        let launch = Launch {
            card,
            kind: RunKind::Work,
            role: Some("worker".into()),
            instance: Some(1),
            harness: Some("claude-code".into()),
            entry_seq: store.card(card).unwrap().entry_seq,
            resumed_from: None,
            session: None,
            sandboxed: true,
            trial: false,
        };
        let work = store.claim_run(&launch, 4).unwrap();
        let agent = store.actor_for(&work.token).unwrap().unwrap();
        let gesture = store.ask_gesture(&agent, card, &gesture(true), 5).unwrap();
        assert_eq!(gesture.created_by, store.card(card).unwrap().frozen.unwrap().by);
        let ending = RunEnding {
            cause,
            note: None,
            verify: None,
            reset_at: None,
            head_sha: None,
            usage: Usage::default(),
        };
        store.end_run(work.run.id, &ending, 6).unwrap();

        let frozen = store.card(card).unwrap().frozen;
        assert_eq!(frozen.map(|f| f.until_cards), Some(vec![gesture.id]), "{cause:?}");
        let kept = store.card(gesture.id).unwrap();
        assert_eq!((kept.status, kept.archived_at), (Status::Todo, None), "{cause:?}");
    }
}

#[test]
fn an_agent_asks_a_gesture_from_its_own_card_only() {
    let (store, card) = board();
    store.move_card(&USER, card, Status::Todo, None, None, 3).unwrap();
    let new = NewCard {
        project: "demo".into(),
        title: "Elsewhere".into(),
        description: String::new(),
        status: Some(Status::Backlog),
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    let elsewhere = store.create_card(&USER, &new, 3).unwrap().id;
    let launch = Launch {
        card,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("claude-code".into()),
        entry_seq: store.card(card).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    let work = store.claim_run(&launch, 4).unwrap();
    let agent = store.actor_for(&work.token).unwrap().unwrap();
    let before = store.last_event_id().unwrap();
    let refused = store.ask_gesture(&agent, elsewhere, &gesture(false), 5);
    assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");
    assert_eq!(store.last_event_id().unwrap(), before);
}
