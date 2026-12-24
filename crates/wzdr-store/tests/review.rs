//! Verdicts, and the validation by delegation that rests on them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection;
use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, CardId, EndCause, NewCard, NewProject, ReviewState, RunKind, Status, Usage, Verdict,
};
use wzdr_core::snapshot::Launch;
use wzdr_store::{Claimed, RunEnding, Store};

const USER: Actor = Actor::Human;

fn project() -> NewProject {
    NewProject {
        slug: "demo".into(),
        name: "Demo".into(),
        repo: "/srv/demo".into(),
        main_branch: None,
        verify_cmd: None,
    }
}

fn card(store: &Store, status: Status) -> CardId {
    let new = NewCard {
        project: "demo".into(),
        title: "A card".into(),
        description: String::new(),
        status: Some(status),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    store.create_card(&USER, &new, 2).unwrap().id
}

fn claim(store: &Store, card: CardId, kind: RunKind, role: &str) -> Claimed {
    let launch = Launch {
        card,
        kind,
        role: Some(role.into()),
        instance: Some(1),
        harness: Some("claude-code".into()),
        entry_seq: store.card(card).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    store.claim_run(&launch, 3).unwrap()
}

fn end(store: &Store, claimed: &Claimed) {
    let ending = RunEnding {
        cause: EndCause::Delivered,
        note: None,
        verify: None,
        reset_at: None,
        head_sha: None,
        usage: Usage::default(),
    };
    store.end_run(claimed.run.id, &ending, 5).unwrap();
}

/// A card in `review`, worked on by a worker, with a QC's review run going.
fn under_review(store: &Store) -> (CardId, Claimed, Actor) {
    let id = card(store, Status::Todo);
    let work = claim(store, id, RunKind::Work, "worker");
    let worker = store.actor_for(&work.token).unwrap().unwrap();
    store.move_card(&worker, id, Status::Review, None, None, 4).unwrap();
    end(store, &work);
    let review = claim(store, id, RunKind::Review, "qc");
    let qc = store.actor_for(&review.token).unwrap().unwrap();
    (id, review, qc)
}

fn board() -> Store {
    let store = Store::open_in_memory(1).unwrap();
    store.create_project(&USER, &project(), 1).unwrap();
    store
}

#[test]
fn t8_a_verdict_records_who_and_what_and_changes_are_all_or_nothing() {
    approval_records_what_was_read_and_who_read_it();
    changes_count_a_round_with_their_comment();
}

fn approval_records_what_was_read_and_who_read_it() {
    let store = board();
    let (id, _, qc) = under_review(&store);
    let card = store.review_card(&qc, id, Verdict::Approve, Some("fine"), Some("abc"), 6).unwrap();
    assert_eq!(card.review_state, Some(ReviewState::Approved));
    assert_eq!(card.approved_sha.as_deref(), Some("abc"));
    assert_eq!(card.reviewed_by.as_deref(), Some("qc-1"));
    assert_eq!(card.reviewed_harness.as_deref(), Some("claude-code"));
    assert_eq!((card.status, card.rework_rounds), (Status::Review, 0));
    assert_eq!(store.comments(id).unwrap()[0].body, "fine");
}

fn changes_count_a_round_with_their_comment() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("wzdr.db");
    let store = Store::open(&path, &home.path().join("backups"), 1).unwrap();
    store.create_project(&USER, &project(), 1).unwrap();
    let (id, _, qc) = under_review(&store);

    let raw = Connection::open(&path).unwrap();
    raw.execute_batch(
        "CREATE TRIGGER no_comment BEFORE INSERT ON comments
         BEGIN SELECT RAISE(ABORT, 'no comment'); END",
    )
    .unwrap();
    let (before, events) = (store.card(id).unwrap(), store.last_event_id().unwrap());
    let failed = store.review_card(&qc, id, Verdict::Changes, Some("redo"), None, 6);
    assert!(failed.is_err());
    assert_eq!(store.card(id).unwrap(), before, "the verdict is rolled back with its comment");
    assert_eq!(store.last_event_id().unwrap(), events);

    raw.execute_batch("DROP TRIGGER no_comment").unwrap();
    let card = store.review_card(&qc, id, Verdict::Changes, Some("redo"), None, 7).unwrap();
    assert_eq!(card.review_state, Some(ReviewState::ChangesRequested));
    assert_eq!((card.status, card.rework_rounds), (Status::InProgress, 1));
    assert_eq!(card.approved_sha, None);
    let comments = store.comments(id).unwrap();
    assert_eq!((comments[0].author.as_str(), comments[0].body.as_str()), ("qc-1", "redo"));
}

#[test]
fn delegation_judges_the_approval_against_the_authors_harness() {
    let store = board();
    let (id, review, qc) = under_review(&store);
    store.review_card(&qc, id, Verdict::Approve, None, Some("abc"), 6).unwrap();
    end(&store, &review);

    // Approved by the author's own harness under `prefer`, then the rule is tightened.
    store.set_setting(&USER, "review.cross_harness", "require", 7).unwrap();
    let refused = store.move_card(&Actor::Lead, id, Status::Done, None, Some("abc"), 8);
    assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");

    store.set_setting(&USER, "review.cross_harness", "prefer", 9).unwrap();
    let moved = store.move_card(&Actor::Lead, id, Status::Done, None, Some("abd"), 10);
    assert!(matches!(moved, Err(Error::Conflict(_))), "the branch moved: {moved:?}");
    let done = store.move_card(&Actor::Lead, id, Status::Done, None, Some("abc"), 11).unwrap();
    assert!(done.delegated);
    assert_eq!(done.validated_by.as_deref(), Some("lead"));
}
