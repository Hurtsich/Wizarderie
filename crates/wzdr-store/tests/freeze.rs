//! Frozen cards, and what thaws them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, CardId, EndCause, NewCard, NewFreeze, NewProject, NewRequest, RequestAnswer,
    RequestForm, RequestKind, RunKind, Status, Usage,
};
use wzdr_core::snapshot::Launch;
use wzdr_store::{RunEnding, Store};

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

fn card(store: &Store) -> CardId {
    let new = NewCard {
        project: "demo".into(),
        title: "A card".into(),
        description: String::new(),
        status: Some(Status::Todo),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    store.create_card(&USER, &new, 2).unwrap().id
}

fn waiting_for(until_cards: Vec<CardId>, until_request: Option<i64>) -> NewFreeze {
    NewFreeze { reason: "waits".into(), until_cards, until_request }
}

fn validate(store: &Store, id: CardId) {
    store.move_card(&USER, id, Status::Done, None, Some("abc"), 3).unwrap();
}

fn merge(store: &Store, id: CardId) {
    let launch = Launch {
        card: id,
        kind: RunKind::Merge,
        role: None,
        instance: None,
        harness: None,
        entry_seq: store.card(id).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    let claimed = store.claim_run(&launch, 4).unwrap();
    store.mark_merged(claimed.run.id, id, "abc", &["a.txt".into()], 5).unwrap();
}

/// The queue closes its run: the card can be claimed for another merge.
fn close_merge(store: &Store, id: CardId) {
    let run = store.runs(Some(id), true).unwrap()[0].id;
    let ending = RunEnding {
        cause: EndCause::Merged,
        note: None,
        verify: None,
        reset_at: None,
        head_sha: None,
        usage: Usage::default(),
    };
    store.end_run(run, &ending, 5).unwrap();
}

fn ask(store: &Store, id: CardId) -> i64 {
    let new = NewRequest {
        kind: RequestKind::Trial,
        text: "try it".into(),
        form: RequestForm { steps: vec!["try it".into()], ..Default::default() },
        freeze: false,
    };
    store.ask(&USER, id, &new, 3).unwrap().id
}

fn frozen(store: &Store, id: CardId) -> bool {
    store.card(id).unwrap().frozen.is_some()
}

fn last_kinds(store: &Store, count: usize) -> Vec<String> {
    let events = store.events_after(0, 1000).unwrap();
    events[events.len() - count..].iter().map(|e| e.kind.clone()).collect()
}

#[test]
fn t9_a_freeze_on_cards_lifts_when_the_last_one_is_merged() {
    let store = board();
    let (waiting, first, second) = (card(&store), card(&store), card(&store));
    store.freeze_card(&USER, waiting, &waiting_for(vec![first, second], None), 2).unwrap();

    validate(&store, first);
    validate(&store, second);
    assert!(frozen(&store, waiting), "validated is not merged");

    merge(&store, first);
    assert!(frozen(&store, waiting), "one of the two");

    let entries = store.card(waiting).unwrap().entry_seq;
    merge(&store, second);
    assert!(!frozen(&store, waiting));
    assert_eq!(store.card(waiting).unwrap().entry_seq, entries, "no answer, no new entry");
    let thaw = store.events_after(0, 1000).unwrap().pop().unwrap();
    assert_eq!((thaw.kind.as_str(), thaw.actor.as_str()), ("card.unfrozen", "system"));
    assert_eq!((thaw.card_id, thaw.data["auto"].as_bool()), (Some(waiting), Some(true)));

    // What has happened is not something to wait for.
    let met = store.freeze_card(&USER, waiting, &waiting_for(vec![first], None), 6);
    assert!(matches!(met, Err(Error::Conflict(_))), "{met:?}");
}

#[test]
fn t10_an_answer_thaws_with_a_new_entry_and_a_withdrawal_without() {
    let store = board();
    let (answered, withdrawn) = (card(&store), card(&store));
    let first = ask(&store, answered);
    let second = ask(&store, withdrawn);
    store.freeze_card(&USER, answered, &waiting_for(Vec::new(), Some(first)), 3).unwrap();
    store.freeze_card(&USER, withdrawn, &waiting_for(Vec::new(), Some(second)), 3).unwrap();
    let entries = store.card(answered).unwrap().entry_seq;

    let answer =
        RequestAnswer { choice: Some("passed".into()), values: Default::default(), text: None };
    store.answer(&USER, first, &answer, 4).unwrap();
    assert!(!frozen(&store, answered));
    assert_eq!(store.card(answered).unwrap().entry_seq, entries + 1);
    assert!(frozen(&store, withdrawn), "the other card waits for its own request");
    assert_eq!(last_kinds(&store, 2), ["request.answered", "card.unfrozen"]);

    store.withdraw(&USER, second, 5).unwrap();
    assert!(!frozen(&store, withdrawn));
    assert_eq!(store.card(withdrawn).unwrap().entry_seq, entries);
}

#[test]
fn a_freeze_with_no_trigger_waits_for_a_hand() {
    let store = board();
    let (waiting, other) = (card(&store), card(&store));
    store.freeze_card(&USER, waiting, &waiting_for(Vec::new(), None), 2).unwrap();

    // Every event that could thaw a card happens around it.
    validate(&store, other);
    merge(&store, other);
    let request = ask(&store, waiting);
    store.withdraw(&USER, request, 6).unwrap();
    assert!(frozen(&store, waiting));

    store.unfreeze_card(&USER, waiting, 7).unwrap();
    assert!(!frozen(&store, waiting));
}

#[test]
fn a_merged_card_that_was_reopened_is_not_waited_out_and_an_archived_card_stays_frozen() {
    let store = board();
    let (waiting, shelved, first, second) =
        (card(&store), card(&store), card(&store), card(&store));
    store.freeze_card(&USER, waiting, &waiting_for(vec![first, second], None), 2).unwrap();
    store.freeze_card(&USER, shelved, &waiting_for(vec![second], None), 2).unwrap();
    store.archive_card(&USER, shelved, 2).unwrap();

    validate(&store, first);
    merge(&store, first);
    store.move_card(&USER, first, Status::Todo, None, None, 5).unwrap();
    validate(&store, second);
    merge(&store, second);

    assert!(frozen(&store, waiting), "merged once, but open again");
    assert!(frozen(&store, shelved), "nothing changes on an archived card");
}

#[test]
fn a_freeze_keeps_what_it_replaces_and_refuses_what_it_cannot_wait_for() {
    let store = board();
    let (waiting, other) = (card(&store), card(&store));
    let on_itself = store.freeze_card(&USER, waiting, &waiting_for(vec![waiting], None), 2);
    assert!(matches!(on_itself, Err(Error::Invalid(_))), "{on_itself:?}");
    let no_card = store.freeze_card(&USER, waiting, &waiting_for(vec![999], None), 2);
    assert!(matches!(no_card, Err(Error::NotFound(_))), "{no_card:?}");
    let no_request = store.freeze_card(&USER, waiting, &waiting_for(Vec::new(), Some(999)), 2);
    assert!(matches!(no_request, Err(Error::NotFound(_))), "{no_request:?}");
    assert!(!frozen(&store, waiting));

    store.freeze_card(&USER, waiting, &waiting_for(vec![other], None), 2).unwrap();
    store.freeze_card(&Actor::Lead, waiting, &waiting_for(Vec::new(), None), 3).unwrap();
    let event = store.events_after(0, 1000).unwrap().pop().unwrap();
    assert_eq!(event.data["replaced"]["until_cards"], serde_json::json!([other]));
}

#[test]
fn the_user_validating_a_frozen_card_thaws_it() {
    let store = board();
    let waiting = card(&store);
    store.freeze_card(&USER, waiting, &waiting_for(Vec::new(), None), 2).unwrap();
    validate(&store, waiting);
    assert!(!frozen(&store, waiting));
    assert_eq!(last_kinds(&store, 2), ["card.validated", "card.unfrozen"]);
}

#[test]
fn a_freeze_on_a_reopened_card_waits_for_its_second_merge() {
    let store = board();
    let (early, late, first, other) = (card(&store), card(&store), card(&store), card(&store));
    store.freeze_card(&USER, early, &waiting_for(vec![first], None), 2).unwrap();
    validate(&store, first);
    merge(&store, first);
    close_merge(&store, first);
    assert!(!frozen(&store, early));

    store.move_card(&USER, first, Status::Todo, None, None, 5).unwrap();
    assert!(!frozen(&store, early), "a card that already left is not frozen again");
    store.freeze_card(&USER, late, &waiting_for(vec![first], None), 5).unwrap();

    validate(&store, first);
    // Another merge makes the store look at every frozen card again.
    validate(&store, other);
    merge(&store, other);
    assert!(frozen(&store, late), "validated again, not merged again");

    merge(&store, first);
    assert!(!frozen(&store, late));
}
