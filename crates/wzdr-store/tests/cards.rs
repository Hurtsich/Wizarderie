//! Cards: creation, edits, moves and their effects.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, Card, CardPatch, NewCard, NewProject, NewRequest, Priority, RequestAnswer, RequestForm,
    RequestKind, Status, Verdict,
};
use wzdr_store::{CardFilter, Store};

const USER: Actor = Actor::Human;

fn board() -> Store {
    let store = Store::open_in_memory(1).unwrap();
    for slug in ["demo", "other"] {
        let new = NewProject {
            slug: slug.into(),
            name: slug.into(),
            repo: format!("/srv/{slug}"),
            main_branch: None,
            verify_cmd: None,
        };
        store.create_project(&USER, &new, 1).unwrap();
    }
    store
}

fn new(project: &str, status: Status) -> NewCard {
    NewCard {
        project: project.into(),
        title: "A card".into(),
        description: String::new(),
        status: Some(status),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: None,
        parent_id: None,
        proposal: false,
    }
}

fn card(store: &Store, status: Status) -> Card {
    store.create_card(&USER, &new("demo", status), 2).unwrap()
}

fn patch() -> CardPatch {
    CardPatch {
        title: None,
        description: None,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
    }
}

fn parented(parent: i64) -> CardPatch {
    CardPatch { parent_id: Some(parent), ..patch() }
}

fn to(store: &Store, id: i64, status: Status) -> Card {
    store.move_card(&USER, id, status, None, None, 3).unwrap()
}

#[test]
fn t6_each_new_entry_counts_once_and_a_reorder_counts_nothing() {
    let store = board();
    let card = card(&store, Status::Backlog);
    let id = card.id;
    assert_eq!(card.entry_seq, 0);

    assert_eq!(to(&store, id, Status::Todo).entry_seq, 1);

    let before = store.card(id).unwrap();
    let moved = store.move_card(&USER, id, Status::Todo, Some(7.5), None, 4).unwrap();
    assert_eq!(moved, Card { position: 7.5, updated_at: 4, ..before });
    assert_eq!(store.move_card(&USER, id, Status::Todo, None, None, 5).unwrap(), moved);

    assert_eq!(to(&store, id, Status::Review).entry_seq, 2);
    let changed = store.review_card(&USER, id, Verdict::Changes, Some("again"), None, 6).unwrap();
    assert_eq!((changed.status, changed.entry_seq, changed.entered_at), (Status::InProgress, 3, 6));
    assert_eq!(store.relaunch_card(&USER, id, 7).unwrap().entry_seq, 4);

    let ask = NewRequest {
        kind: RequestKind::Trial,
        text: "try it".into(),
        form: RequestForm { steps: vec!["try it".into()], ..Default::default() },
        freeze: true,
    };
    let request = store.ask(&USER, id, &ask, 8).unwrap();
    assert_eq!(store.card(id).unwrap().entry_seq, 4, "asking is not an entry");
    let answer = RequestAnswer {
        choice: Some("passed".into()),
        values: Default::default(),
        text: Some("done".into()),
    };
    store.answer(&USER, request.id, &answer, 9).unwrap();
    assert_eq!(store.card(id).unwrap().entry_seq, 5);
}

#[test]
fn t7_a_validation_is_recorded_and_a_reopen_clears_it() {
    let store = board();
    let id = card(&store, Status::Review).id;
    store.review_card(&USER, id, Verdict::Approve, None, Some("abc"), 3).unwrap();

    let done = store.move_card(&USER, id, Status::Done, None, Some("def"), 4).unwrap();
    assert_eq!(
        (done.validated_by.as_deref(), done.validated_at, done.validated_sha.as_deref()),
        (Some("user"), Some(4), Some("def"))
    );
    assert!(!done.delegated);

    let open = to(&store, id, Status::InProgress);
    assert_eq!((open.validated_by, open.validated_at, open.validated_sha), (None, None, None));
    assert_eq!((open.review_state, open.reviewed_by, open.approved_sha), (None, None, None));
    let reopened = store.events_after(0, 100).unwrap().pop().unwrap();
    assert_eq!(reopened.kind, "card.reopened");
    assert_eq!(reopened.data["was_validated_by"], "user");
}

#[test]
fn a_card_born_waiting_for_a_run_has_entered_once_and_review_starts_blank() {
    let store = board();
    assert_eq!(card(&store, Status::Todo).entry_seq, 1);
    let id = card(&store, Status::Review).id;
    assert_eq!(store.card(id).unwrap().entry_seq, 1);

    store.review_card(&USER, id, Verdict::Approve, None, Some("abc"), 3).unwrap();
    assert!(to(&store, id, Status::InProgress).review_state.is_some());
    let back = to(&store, id, Status::Review);
    assert_eq!((back.review_state, back.reviewed_by, back.approved_sha), (None, None, None));

    let nowhere = store.move_card(&USER, id, Status::Review, Some(f64::NAN), None, 4);
    assert!(matches!(nowhere, Err(Error::Invalid(_))), "{nowhere:?}");
}

#[test]
fn a_parent_of_another_project_is_refused_at_creation() {
    let store = board();
    let parent = store.create_card(&USER, &new("other", Status::Backlog), 2).unwrap();
    let child = NewCard { parent_id: Some(parent.id), ..new("demo", Status::Backlog) };
    let before = store.last_event_id().unwrap();

    assert!(matches!(store.create_card(&USER, &child, 3), Err(Error::Invalid(_))));
    assert_eq!(store.last_event_id().unwrap(), before);
    let all = CardFilter { project: Some("demo".into()), ..CardFilter::default() };
    assert_eq!(store.cards(&all).unwrap(), []);

    let unknown = NewCard { parent_id: Some(999), ..new("demo", Status::Backlog) };
    assert!(matches!(store.create_card(&USER, &unknown, 3), Err(Error::NotFound(_))));
}

#[test]
fn a_cycle_of_any_length_is_refused_at_edit() {
    let store = board();
    let cards: Vec<i64> = (0..4).map(|_| card(&store, Status::Backlog).id).collect();
    for pair in cards.windows(2) {
        store.update_card(&USER, pair[1], &parented(pair[0]), 3).unwrap();
    }
    let before = store.last_event_id().unwrap();

    // The first card under the fourth: three links away.
    let refused = store.update_card(&USER, cards[0], &parented(cards[3]), 4);
    assert!(matches!(refused, Err(Error::Invalid(_))), "{refused:?}");
    assert_eq!(store.card(cards[0]).unwrap().parent_id, None);
    assert_eq!(store.last_event_id().unwrap(), before);

    assert_eq!(store.update_card(&USER, cards[3], &parented(0), 4).unwrap().parent_id, None);
}

#[test]
fn an_edit_journals_what_changed_and_a_new_reviewer_clears_the_verdict() {
    let store = board();
    let id = card(&store, Status::Review).id;
    store.review_card(&USER, id, Verdict::Approve, None, Some("abc"), 3).unwrap();

    let edit = CardPatch {
        title: Some("Another".into()),
        description: Some("long".into()),
        priority: Some(Priority::Urgent),
        reviewer: Some("qc".into()),
        assignee: Some(String::new()),
        parent_id: None,
    };
    let edited = store.update_card(&USER, id, &edit, 4).unwrap();
    assert_eq!((edited.assignee, edited.review_state, edited.approved_sha), (None, None, None));
    let event = store.events_after(0, 100).unwrap().pop().unwrap();
    assert_eq!(event.kind, "card.updated");
    assert_eq!(event.data["description"], serde_json::json!({"changed": true}));
    assert_eq!(event.data["title"], serde_json::json!({"from": "A card", "to": "Another"}));
    assert_eq!(event.data["assignee"], serde_json::json!({"from": "worker", "to": null}));

    store.update_card(&USER, id, &edit, 5).unwrap();
    assert_eq!(store.last_event_id().unwrap(), event.id, "the same edit changes nothing");
}

#[test]
fn cards_are_listed_by_column_and_position_and_the_archived_apart() {
    let store = board();
    let later = card(&store, Status::Todo);
    let first = card(&store, Status::Backlog);
    let second = card(&store, Status::Backlog);
    assert!(second.position > first.position);
    let elsewhere = store.create_card(&USER, &new("other", Status::Todo), 2).unwrap();

    let ids = |filter: CardFilter| -> Vec<i64> {
        store.cards(&filter).unwrap().iter().map(|c| c.id).collect()
    };
    let demo = Some("demo".to_owned());
    assert_eq!(
        ids(CardFilter { project: demo.clone(), ..CardFilter::default() }),
        [first.id, second.id, later.id]
    );
    assert_eq!(
        ids(CardFilter { status: Some(Status::Todo), ..CardFilter::default() }),
        [later.id, elsewhere.id]
    );

    store.archive_card(&USER, first.id, 3).unwrap();
    assert_eq!(
        ids(CardFilter { project: demo.clone(), ..CardFilter::default() }),
        [second.id, later.id]
    );
    assert_eq!(
        ids(CardFilter { project: demo, archived: true, ..CardFilter::default() }),
        [first.id]
    );
}

#[test]
fn t13_the_holder_filter_is_the_assignee_or_the_reviewer() {
    let store = board();
    let make = |title: &str, assignee: Option<&str>, reviewer: Option<&str>| {
        let new = NewCard {
            title: title.into(),
            assignee: assignee.map(str::to_owned),
            reviewer: reviewer.map(str::to_owned),
            ..new("demo", Status::Todo)
        };
        store.create_card(&USER, &new, 2).unwrap().id
    };
    let assigned = make("assigned", Some("user"), None);
    let reviewed = make("reviewed", Some("worker"), Some("user"));
    let _lead = make("lead's", Some("lead"), Some("qc"));
    let _nobody = make("nobody's", None, None);
    let ids = |name: &str| -> Vec<i64> {
        let filter = CardFilter { holder: Some(name.into()), ..CardFilter::default() };
        store.cards(&filter).unwrap().iter().map(|c| c.id).collect()
    };
    assert_eq!(ids("user"), [assigned, reviewed]);
    assert_eq!(ids("nobody-at-all"), [] as [i64; 0]);
    // A project and a holder narrow each other.
    let both = CardFilter {
        project: Some("demo".into()),
        holder: Some("lead".into()),
        ..CardFilter::default()
    };
    assert_eq!(store.cards(&both).unwrap().len(), 1);
}
