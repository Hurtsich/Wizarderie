//! Requests: asked on a card, answered by the user, withdrawn.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, CardId, NewCard, NewProject, NewRequest, RequestAnswer, RequestKind,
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
        text: "é".repeat(400),
        options: vec!["yes".into(), "no".into()],
        freeze,
    }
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

    let answer = RequestAnswer { options: vec![1], text: Some("later".into()) };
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

    let answer = RequestAnswer { options: Vec::new(), text: None };
    let answered = store.answer(&USER, request, &answer, 5);
    assert!(matches!(answered, Err(Error::Conflict(_))), "{answered:?}");
    let withdrawn = store.withdraw(&USER, request, 5);
    assert!(matches!(withdrawn, Err(Error::Conflict(_))), "{withdrawn:?}");
    assert_eq!(store.last_event_id().unwrap(), before);
}
