//! Requests: asked on a card, answered by the user, withdrawn.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, CardId, Choice, NewCard, NewGesture, NewProject, NewRequest, RequestAnswer, RequestForm,
    RequestKind, Status,
};
use wzdr_store::Store;

const USER: Actor = Actor::Human;

fn board() -> (Store, CardId, CardId) {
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
        status: None,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    let first = store.create_card(&USER, &new, 2).unwrap().id;
    let second = store.create_card(&USER, &new, 2).unwrap().id;
    (store, first, second)
}

fn decision(freeze: bool) -> NewRequest {
    NewRequest {
        kind: RequestKind::Decision,
        text: "é".repeat(300),
        form: RequestForm {
            options: vec![choice("yes", true), choice("no", false)],
            why: "it is cheaper".into(),
            ..Default::default()
        },
        freeze,
    }
}

fn choice(id: &str, recommended: bool) -> Choice {
    Choice {
        id: id.into(),
        label: format!("Label of {id}"),
        implies: String::new(),
        pros: vec![],
        cons: vec![],
        recommended,
    }
}

fn picked(id: &str) -> RequestAnswer {
    RequestAnswer { choice: Some(id.into()), values: Default::default(), text: None }
}

#[test]
fn an_asked_freeze_waits_for_the_answer_with_the_start_of_the_question() {
    let (store, card, _) = board();
    let request = store.ask(&Actor::Lead, card, &decision(true), 3).unwrap();
    assert_eq!((request.asked_by.as_str(), request.run_id), ("lead", None));

    let frozen = store.card(card).unwrap().frozen.unwrap();
    assert_eq!((frozen.until_request, frozen.by.as_str()), (Some(request.id), "lead"));
    // The limit of a reason counts characters, not bytes.
    assert_eq!(frozen.reason.chars().count(), 300);
    let kinds: Vec<_> = store.events_after(0, 100).unwrap().into_iter().map(|e| e.kind).collect();
    assert_eq!(kinds[kinds.len() - 2..], ["request.asked", "card.frozen"]);

    let answer = RequestAnswer { text: Some("later".into()), ..picked("no") };
    let answered = store.answer(&USER, request.id, &answer, 4).unwrap();
    assert_eq!(answered.answer, Some(answer));
    assert_eq!((answered.answered_by.as_deref(), answered.answered_at), (Some("user"), Some(4)));
    assert_eq!(store.card(card).unwrap().frozen, None);
}

#[test]
fn requests_are_listed_by_card_and_by_whether_they_are_open() {
    let (store, first, second) = board();
    let a = store.ask(&USER, first, &decision(false), 3).unwrap().id;
    let b = store.ask(&USER, second, &decision(false), 3).unwrap().id;
    store.withdraw(&USER, a, 4).unwrap();

    let ids = |card, open| -> Vec<i64> {
        store.requests(card, open).unwrap().iter().map(|r| r.id).collect()
    };
    assert_eq!(ids(None, false), [a, b]);
    assert_eq!(ids(None, true), [b]);
    assert_eq!(ids(Some(first), false), [a]);
    assert_eq!(ids(Some(first), true), [] as [i64; 0]);
}

#[test]
fn nothing_closes_a_request_of_an_archived_card() {
    let (store, card, _) = board();
    let request = store.ask(&USER, card, &decision(false), 3).unwrap().id;
    store.archive_card(&USER, card, 4).unwrap();
    let before = store.last_event_id().unwrap();

    let answer = picked("yes");
    let answered = store.answer(&USER, request, &answer, 5);
    assert!(matches!(answered, Err(Error::Conflict(_))), "{answered:?}");
    let withdrawn = store.withdraw(&USER, request, 5);
    assert!(matches!(withdrawn, Err(Error::Conflict(_))), "{withdrawn:?}");
    assert_eq!(store.last_event_id().unwrap(), before);
}

#[test]
fn t9_a_request_keeps_its_form_and_an_answer_thaws_it_before_it_is_applied() {
    let (store, card, _) = board();
    let asked = decision(true);
    let request = store.ask(&Actor::Lead, card, &asked, 3).unwrap();
    // Read back equal, by the card's list and by its own route.
    assert_eq!(request.form, asked.form);
    assert_eq!(store.request(request.id).unwrap(), request);
    assert!(matches!(store.request(999), Err(Error::NotFound(_))));
    assert_eq!((request.applied_by, request.applied_at, request.applied_note), (None, None, None));

    let entries = store.card(card).unwrap().entry_seq;
    let answered = store.answer(&USER, request.id, &picked("yes"), 4).unwrap();
    assert_eq!(answered.answer, Some(picked("yes")));
    // The card thawed in the same call, and has a new entry (K3).
    let after = store.card(card).unwrap();
    assert_eq!((after.frozen, after.entry_seq), (None, entries + 1));

    let before = store.card(card).unwrap();
    let marks = store.events_after(0, 1000).unwrap().len();
    let applied = store.mark_applied(&Actor::Lead, request.id, Some("  done  "), 5).unwrap();
    assert_eq!(
        (applied.applied_by.as_deref(), applied.applied_at, applied.applied_note.as_deref()),
        (Some("lead"), Some(5), Some("done"))
    );
    let events = store.events_after(0, 1000).unwrap();
    assert_eq!(events.len(), marks + 1);
    let last = events.last().unwrap();
    assert_eq!(last.kind, "request.applied");
    assert_eq!(last.data, serde_json::json!({"id": request.id, "note": "done"}));
    // It moves no card and gives no entry.
    assert_eq!(store.card(card).unwrap(), before);
    // Once.
    let twice = store.mark_applied(&USER, request.id, None, 6);
    assert!(matches!(twice, Err(Error::Conflict(_))), "{twice:?}");
}

#[test]
fn t10_unapplied_lists_the_answers_nobody_applied_oldest_first() {
    let (store, first, second) = board();
    let ask = |card, at| store.ask(&USER, card, &decision(false), at).unwrap().id;
    let (open, withdrawn, applied, answered, later, archived) =
        (ask(first, 3), ask(first, 3), ask(first, 3), ask(first, 3), ask(first, 3), ask(second, 3));
    store.withdraw(&USER, withdrawn, 4).unwrap();
    // The newest answer is given first: the list goes by the answer's time, not by the id.
    store.answer(&USER, later, &picked("yes"), 5).unwrap();
    store.answer(&USER, answered, &picked("no"), 6).unwrap();
    store.answer(&USER, applied, &picked("yes"), 7).unwrap();
    store.mark_applied(&USER, applied, None, 8).unwrap();
    store.answer(&USER, archived, &picked("yes"), 9).unwrap();
    store.archive_card(&USER, second, 10).unwrap();

    let ids: Vec<_> = store.unapplied().unwrap().iter().map(|r| r.id).collect();
    assert_eq!(ids, [later, answered]);
    assert!(!ids.contains(&open));
}

#[test]
fn t23_a_request_outlives_the_run_that_asked_it_whatever_its_end() {
    use wzdr_core::model::{EndCause, RunKind, Status, Usage};
    use wzdr_core::snapshot::Launch;
    use wzdr_store::RunEnding;
    // `asked` is the end of a run that asked and stopped; the two others are a failure and a stop.
    for cause in [EndCause::Asked, EndCause::HarnessError, EndCause::ByHuman] {
        let (store, card, _) = board();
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
        let request = store.ask(&agent, card, &decision(true), 5).unwrap();
        let ending = RunEnding {
            cause,
            note: None,
            verify: None,
            reset_at: None,
            head_sha: None,
            usage: Usage::default(),
        };
        store.end_run(work.run.id, &ending, 6).unwrap();

        let after = store.request(request.id).unwrap();
        assert_eq!((after.answered_at, after.withdrawn_at), (None, None), "{cause:?}");
        let frozen = store.card(card).unwrap().frozen;
        assert_eq!(frozen.and_then(|f| f.until_request), Some(request.id), "{cause:?}");
    }
}

fn plug() -> NewGesture {
    NewGesture { title: "Plug the cable".into(), description: "plug it in".into(), freeze: true }
}

/// a freeze asked with a request or a gesture joins the one the card has; it never replaces it.
#[test]
fn a_request_and_a_gesture_asked_with_a_freeze_both_hold_the_card_in_either_order() {
    for gesture_first in [false, true] {
        let (store, card, _) = board();
        let entries = store.card(card).unwrap().entry_seq;
        let mut ask = decision(true);
        ask.text = "Which palette?".into();
        let (request, gesture) = if gesture_first {
            let gesture = store.ask_gesture(&Actor::Lead, card, &plug(), 3).unwrap();
            (store.ask(&Actor::Lead, card, &ask, 4).unwrap(), gesture)
        } else {
            let request = store.ask(&Actor::Lead, card, &ask, 3).unwrap();
            (request, store.ask_gesture(&Actor::Lead, card, &plug(), 4).unwrap())
        };
        let frozen = store.card(card).unwrap().frozen.unwrap();
        let held = (frozen.until_request, frozen.until_cards.clone());
        assert_eq!(held, (Some(request.id), vec![gesture.id]), "gesture first: {gesture_first}");
        assert!(frozen.reason.contains("Plug the cable"), "{}", frozen.reason);

        // The first fact alone thaws nothing, whichever it is...
        let answer_first = !gesture_first;
        if answer_first {
            store.answer(&USER, request.id, &picked("yes"), 5).unwrap();
        } else {
            store.move_card(&USER, gesture.id, Status::Done, None, None, 5).unwrap();
        }
        assert!(store.card(card).unwrap().frozen.is_some(), "one fact of two thaws nothing");
        // ...the second does, and the answer gives the card its new entry.
        if answer_first {
            store.move_card(&USER, gesture.id, Status::Done, None, None, 6).unwrap();
        } else {
            store.answer(&USER, request.id, &picked("yes"), 6).unwrap();
        }
        let thawed = store.card(card).unwrap();
        assert!(thawed.frozen.is_none());
        assert_eq!(thawed.entry_seq, entries + 1, "gesture first: {gesture_first}");
    }
}

#[test]
fn a_freeze_by_hand_still_replaces_and_a_hand_freeze_is_not_joined() {
    let (store, card, _) = board();
    let request = store.ask(&Actor::Lead, card, &decision(true), 3).unwrap();
    let by_hand = wzdr_core::model::NewFreeze {
        reason: "waits".into(),
        until_cards: Vec::new(),
        until_request: None,
    };
    store.freeze_card(&USER, card, &by_hand, 4).unwrap();
    let frozen = store.card(card).unwrap().frozen.unwrap();
    assert_eq!((frozen.until_request, frozen.reason.as_str()), (None, "waits"), "replaced");
    // Nothing to join: a freeze that waits for a hand is replaced by the next request's.
    let again = store.ask(&Actor::Lead, card, &decision(true), 5).unwrap();
    let frozen = store.card(card).unwrap().frozen.unwrap();
    assert_eq!((frozen.until_request, frozen.reason.contains("waits")), (Some(again.id), false));
    assert_ne!(request.id, again.id);
}
