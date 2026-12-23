//! Cards: creation, edits, moves and their effects.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, Card, CardPatch, EndCause, NewCard, NewProject, NewRepository, NewRequest, Priority,
    RequestAnswer, RequestForm, RequestKind, RunKind, Status, Usage, Verdict,
};
use wzdr_core::snapshot::Launch;
use wzdr_store::{CardFilter, RunEnding, Store};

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
        pull_request: None,
        title: None,
        description: None,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        repo: None,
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
        pull_request: None,
        title: Some("Another".into()),
        description: Some("long".into()),
        priority: Some(Priority::Urgent),
        reviewer: Some("qc".into()),
        assignee: Some(String::new()),
        parent_id: None,
        repo: None,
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

fn with_repos(store: &Store) {
    for (name, path) in [("web", "/srv/demo-web"), ("api", "/srv/demo-api")] {
        let new = NewRepository {
            path: path.into(),
            name: Some(name.into()),
            main_branch: None,
            verify_cmd: None,
        };
        store.add_repo(&USER, "demo", &new, 1).unwrap();
    }
}

#[test]
fn t6_a_card_gets_the_repository_named_then_its_parents_then_none() {
    let store = board();
    with_repos(&store);
    let on = |repo: Option<&str>, parent: Option<i64>| {
        let new = NewCard { parent_id: parent, ..new("demo", Status::Backlog) };
        store.create_card_on(&USER, &new, repo, 3)
    };
    let web = on(Some("web"), None).unwrap();
    assert_eq!(web.repo.as_deref(), Some("web"));
    assert_eq!(store.card(web.id).unwrap().repo.as_deref(), Some("web"), "every read fills it");
    // No name and a parent on `web`: `web`; a name wins over the parent's; `""` is the project's own.
    assert_eq!(on(None, Some(web.id)).unwrap().repo.as_deref(), Some("web"));
    assert_eq!(on(Some("api"), Some(web.id)).unwrap().repo.as_deref(), Some("api"));
    assert_eq!(on(Some(""), Some(web.id)).unwrap().repo, None);
    // No name and no parent: none.
    assert_eq!(on(None, None).unwrap().repo, None);
    // A name the project does not have: 400, and the sentence lists the ones it has.
    let Err(Error::Invalid(sentence)) = on(Some("nope"), None) else { panic!("a 400") };
    assert!(sentence.contains("`nope`") && sentence.contains("api, web"), "{sentence}");
    // A repository of another project is not this project's.
    let other = NewRepository {
        path: "/srv/other-x".into(),
        name: Some("x".into()),
        main_branch: None,
        verify_cmd: None,
    };
    store.add_repo(&USER, "other", &other, 1).unwrap();
    assert!(matches!(on(Some("x"), None), Err(Error::Invalid(_))));
    // `create_card` keeps its signature and gives none.
    assert_eq!(store.create_card(&USER, &new("demo", Status::Backlog), 3).unwrap().repo, None);
    // Every list of cards carries it.
    let all = store.cards(&CardFilter::default()).unwrap();
    assert!(all.iter().any(|c| c.repo.as_deref() == Some("web")));
}

fn on_repo(repo: Option<&str>) -> CardPatch {
    CardPatch { repo: repo.map(str::to_owned), ..patch() }
}

#[test]
fn t7_a_card_changes_repository_until_it_has_run() {
    let store = board();
    with_repos(&store);
    let id = card(&store, Status::Backlog).id;
    let moved = store.update_card(&USER, id, &on_repo(Some("web")), 3).unwrap();
    assert_eq!(moved.repo.as_deref(), Some("web"));
    let event = store.events_after(0, 100).unwrap().into_iter().rfind(|e| e.kind == "card.updated");
    let data = event.unwrap().data;
    assert_eq!(data["repo"], serde_json::json!({"from": null, "to": "web"}));
    // The same repository again changes nothing and writes nothing.
    let before = store.events_after(0, 1000).unwrap().len();
    store.update_card(&USER, id, &on_repo(Some("web")), 4).unwrap();
    assert_eq!(store.events_after(0, 1000).unwrap().len(), before);
    // A name the project does not have is a 400.
    assert!(matches!(
        store.update_card(&USER, id, &on_repo(Some("nope")), 4),
        Err(Error::Invalid(_))
    ));
    // `Some("")` puts it back on the project's own.
    assert_eq!(store.update_card(&USER, id, &on_repo(Some("")), 5).unwrap().repo, None);
    // An agent may not.
    let agent = Actor::Agent {
        role: "worker".into(),
        instance: 1,
        run: 1,
        card: id,
        kind: RunKind::Work,
        harness: "claude-code".into(),
    };
    assert!(matches!(
        store.update_card(&agent, id, &on_repo(Some("web")), 5),
        Err(Error::Forbidden(_))
    ));
}

fn launch(store: &Store, card: i64, kind: RunKind) -> Launch {
    Launch {
        card,
        kind,
        role: Some(if kind == RunKind::Work { "worker" } else { "qc" }.to_owned()),
        instance: Some(1),
        harness: Some("claude-code".to_owned()),
        entry_seq: store.card(card).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    }
}

#[test]
fn t7_a_run_of_any_kind_pins_the_repository() {
    for kind in [RunKind::Work, RunKind::Review] {
        for ended in [false, true] {
            let store = board();
            with_repos(&store);
            let column = if kind == RunKind::Work { Status::Todo } else { Status::Review };
            let id = card(&store, column).id;
            let claimed = store.claim_run(&launch(&store, id, kind), 3).unwrap();
            if ended {
                let ending = RunEnding {
                    cause: EndCause::Delivered,
                    note: None,
                    reset_at: None,
                    head_sha: None,
                    usage: Usage::default(),
                };
                store.end_run(claimed.run.id, &ending, 4).unwrap();
            }
            let Err(Error::Conflict(sentence)) =
                store.update_card(&USER, id, &on_repo(Some("web")), 5)
            else {
                panic!("{kind:?} ended={ended}: a 409");
            };
            assert!(sentence.contains(&format!("card {id}")), "{sentence}");
        }
    }
}
