//! The comments that name the user (plan §9.3).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;
use wzdr_core::model::{Actor, CardId, EndCause, NewCard, NewProject, RunKind, Status, Verdict};
use wzdr_core::snapshot::Launch;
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
    let new = |status| NewCard {
        project: "demo".into(),
        title: "A card".into(),
        description: String::new(),
        status,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    let first = store.create_card(&USER, &new(None), 2).unwrap().id;
    let second = store.create_card(&USER, &new(Some(Status::Review)), 2).unwrap().id;
    (store, first, second)
}

fn mentions_of(store: &Store, kind: &str) -> Vec<serde_json::Value> {
    let events = store.events_after(0, 1000).unwrap();
    events.into_iter().filter(|e| e.kind == kind).map(|e| e.data["mentions"].clone()).collect()
}

#[test]
fn t8_a_comment_naming_the_user_writes_a_row_and_the_event_holds_the_names() {
    let (store, card, other) = board();
    store.comment(&Actor::Lead, card, "@user please look, and @lead too", 10).unwrap();
    let rows = store.unread_mentions().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].card_id, rows[0].author.as_str()), (card, "lead"));
    assert_eq!(rows[0].excerpt, "@user please look, and @lead too");
    // The lead names itself in its own comment: it is not told, the journal does not say it.
    assert_eq!(mentions_of(&store, "card.commented"), [json!(["user"])]);

    // The user's own comment names nobody to the user; a plain comment has no `mentions` at all.
    store.comment(&USER, card, "@user note to self", 11).unwrap();
    store.comment(&USER, card, "nothing here", 12).unwrap();
    assert_eq!(store.unread_mentions().unwrap().len(), 1);
    let kinds = mentions_of(&store, "card.commented");
    assert_eq!(kinds[1], json!(null));
    assert_eq!(kinds[2], json!(null));
    // The comment of the user that names the lead tells the lead through the event.
    store.comment(&USER, card, "@lead take this", 13).unwrap();
    assert_eq!(mentions_of(&store, "card.commented")[3], json!(["lead"]));

    // The excerpt is 200 characters.
    store.comment(&Actor::Lead, other, &format!("@user {}", "é".repeat(500)), 14).unwrap();
    let newest = &store.unread_mentions().unwrap()[0];
    assert_eq!((newest.card_id, newest.excerpt.chars().count()), (other, 200));
}

#[test]
fn t8_the_comment_of_a_verdict_is_parsed_and_a_system_comment_is_not() {
    let (store, _, card) = board();
    // The lead's verdict names the user and itself: one row, and the journal holds `user` only.
    store
        .review_card(&Actor::Lead, card, Verdict::Changes, Some("@user @lead see this"), None, 20)
        .unwrap();
    assert_eq!(store.unread_mentions().unwrap().len(), 1);
    assert_eq!(mentions_of(&store, "card.reviewed"), [json!(["user"])]);
    // The user's verdict naming the lead: no row, the lead is told through the event.
    store.move_card(&USER, card, Status::Review, None, None, 21).unwrap();
    store
        .review_card(&USER, card, Verdict::Approve, Some("@lead and @user"), Some("abc"), 22)
        .unwrap();
    assert_eq!(store.unread_mentions().unwrap().len(), 1);
    assert_eq!(mentions_of(&store, "card.reviewed")[1], json!(["lead"]));

    // A comment of the system names nobody: the merge queue's return is not parsed.
    store.move_card(&USER, card, Status::Done, None, Some("abc"), 24).unwrap();
    let launch = Launch {
        card,
        kind: RunKind::Merge,
        role: None,
        instance: None,
        harness: None,
        entry_seq: store.card(card).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    let merge = store.claim_run(&launch, 25).unwrap();
    store
        .return_card(merge.run.id, card, EndCause::RebaseConflict, "@user @lead conflict", 26)
        .unwrap();
    assert_eq!(store.unread_mentions().unwrap().len(), 1, "the return wrote no row");
    let last = store.events_after(0, 1000).unwrap().pop().unwrap();
    assert_eq!((last.kind.as_str(), last.data["mentions"].clone()), ("card.returned", json!(null)));
}

#[test]
fn t8_reading_leaves_the_other_cards_and_a_second_reading_records_nothing() {
    let (store, card, other) = board();
    store.comment(&Actor::Lead, card, "@user one", 10).unwrap();
    store.comment(&Actor::Lead, other, "@user two", 11).unwrap();
    assert_eq!(store.unread_mentions().unwrap().len(), 2);

    assert_eq!(store.read_mentions(&USER, Some(card), 20).unwrap(), 1);
    let left = store.unread_mentions().unwrap();
    assert_eq!(left.iter().map(|m| m.card_id).collect::<Vec<_>>(), [other]);
    let reads = |store: &Store| {
        store
            .events_after(0, 1000)
            .unwrap()
            .into_iter()
            .filter(|e| e.kind == "mention.read")
            .count()
    };
    assert_eq!(reads(&store), 1);
    let event = store
        .events_after(0, 1000)
        .unwrap()
        .into_iter()
        .find(|e| e.kind == "mention.read")
        .unwrap();
    assert_eq!((event.data, event.card_id), (json!({"count": 1}), Some(card)));
    // A second reading of the same card reads nothing and records nothing.
    assert_eq!(store.read_mentions(&USER, Some(card), 21).unwrap(), 0);
    assert_eq!(reads(&store), 1);
    // All of them.
    assert_eq!(store.read_mentions(&USER, None, 22).unwrap(), 1);
    assert!(store.unread_mentions().unwrap().is_empty());
    assert_eq!(reads(&store), 2);
    // Only the user reads them.
    assert_eq!(store.read_mentions(&Actor::Lead, None, 23).unwrap_err().status(), 403);
}
