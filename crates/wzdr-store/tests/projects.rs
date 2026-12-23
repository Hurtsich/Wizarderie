//! A project's links, its archive and its repository (plan I3 §7).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, NewCard, NewProject, ProjectPatch, ProjectStatus, Status};
use wzdr_store::Store;

const USER: Actor = Actor::Human;

fn store() -> Store {
    Store::open_in_memory(1).unwrap()
}

fn project(store: &Store, slug: &str, name: &str, repo: &str) {
    let new = NewProject {
        slug: slug.into(),
        name: name.into(),
        repo: repo.into(),
        main_branch: None,
        verify_cmd: None,
    };
    store.create_project(&USER, &new, 1).unwrap();
}

fn card(store: &Store, slug: &str) -> i64 {
    let new = NewCard {
        project: slug.into(),
        title: "A card".into(),
        description: String::new(),
        status: Some(Status::Todo),
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    store.create_card(&USER, &new, 2).unwrap().id
}

fn kinds(store: &Store) -> Vec<String> {
    store.events_after(0, 100).unwrap().into_iter().map(|e| e.kind).collect()
}

#[test]
fn t4_projects_by_name_and_their_links() {
    let s = store();
    project(&s, "zeta", "Alpha", "/srv/zeta");
    project(&s, "alpha", "Beta", "/srv/alpha");
    let names: Vec<String> = s.projects().unwrap().into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["Alpha", "Beta"], "by name, not by slug");

    let linked = s.link_project(&USER, "zeta", "alpha", 5).unwrap();
    assert_eq!((linked.builds_on, linked.used_by), (vec!["alpha".to_owned()], vec![]));
    let other = s.project("alpha").unwrap();
    assert_eq!((other.builds_on, other.used_by), (vec![], vec!["zeta".to_owned()]));

    s.unlink_project(&Actor::Lead, "zeta", "alpha", 6).unwrap();
    for slug in ["zeta", "alpha"] {
        let p = s.project(slug).unwrap();
        assert!(p.builds_on.is_empty() && p.used_by.is_empty(), "{slug}");
    }
    let linking: Vec<String> = kinds(&s)
        .into_iter()
        .filter(|k| k.starts_with("project.l") || k.starts_with("project.u"))
        .collect();
    assert_eq!(linking, ["project.linked", "project.unlinked"]);
    // A link that is not there, and a project that is not.
    assert!(matches!(s.unlink_project(&USER, "zeta", "alpha", 7), Err(Error::NotFound(_))));
    assert!(matches!(s.link_project(&USER, "zeta", "nope", 7), Err(Error::NotFound(_))));
    assert!(matches!(
        s.link_project(&USER, "zeta", "alpha", 7)
            .and_then(|_| s.link_project(&USER, "zeta", "alpha", 8)),
        Err(Error::Conflict(_))
    ));
}

#[test]
fn t5_an_archive_waits_for_the_last_open_card() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("wzdr.db");
    let s = Store::open(&path, &home.path().join("backups"), 1).unwrap();
    let side = Connection::open(&path).unwrap();
    project(&s, "demo", "Demo", "/srv/demo");
    let open = card(&s, "demo");
    let refused = s.archive_project(&USER, "demo", 3).unwrap_err();
    assert!(matches!(&refused, Error::Conflict(m) if m.contains("1 open card")), "{refused:?}");
    assert!(matches!(s.archive_project(&Actor::Lead, "demo", 3), Err(Error::Forbidden(_))));

    // A card that is `done` and not merged is still open; merged, it is not.
    side.execute("UPDATE cards SET status = 'done' WHERE id = ?1", [open]).unwrap();
    assert!(matches!(s.archive_project(&USER, "demo", 5), Err(Error::Conflict(_))));
    side.execute("UPDATE cards SET merged_sha = 'abc' WHERE id = ?1", [open]).unwrap();
    // A second card, archived, is not open either.
    let second = card(&s, "demo");
    assert!(matches!(s.archive_project(&USER, "demo", 5), Err(Error::Conflict(_))));
    s.archive_card(&USER, second, 6).unwrap();
    let archived = s.archive_project(&USER, "demo", 7).unwrap();
    assert_eq!(archived.archived_at, Some(7));
    assert!(matches!(s.archive_project(&USER, "demo", 8), Err(Error::Conflict(_))), "twice");
    let new = NewCard {
        project: "demo".into(),
        title: "Late".into(),
        description: String::new(),
        status: None,
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    assert!(matches!(s.create_card(&USER, &new, 9), Err(Error::Conflict(_))));

    let back = s.unarchive_project(&USER, "demo", 10).unwrap();
    assert_eq!(back.archived_at, None);
    assert!(matches!(s.unarchive_project(&USER, "demo", 11), Err(Error::Conflict(_))));
    assert!(s.create_card(&USER, &new, 12).is_ok(), "its lane is back");
    let archiving: Vec<String> = kinds(&s)
        .into_iter()
        .filter(|k| k.ends_with("archived") && k.starts_with("project"))
        .collect();
    assert_eq!(archiving, ["project.archived", "project.unarchived"]);
}

#[test]
fn t6_a_repository_is_one_projects() {
    let s = store();
    project(&s, "first", "First", "/srv/one");
    let again = |slug: &str, repo: &str| NewProject {
        slug: slug.into(),
        name: "x".into(),
        repo: repo.into(),
        main_branch: None,
        verify_cmd: None,
    };
    let events = s.last_event_id().unwrap();
    let Err(Error::Conflict(sentence)) = s.create_project(&USER, &again("second", "/srv/one"), 2)
    else {
        panic!("a second project on the repository");
    };
    assert_eq!(
        sentence,
        "`/srv/one` is already the repository of project `first`: a repository is one project's"
    );
    assert_eq!(s.projects().unwrap().len(), 1);
    assert_eq!(s.last_event_id().unwrap(), events, "nothing written");

    let Err(Error::Conflict(sentence)) = s.create_project(&USER, &again("first", "/srv/two"), 2)
    else {
        panic!("the same slug");
    };
    assert_eq!(sentence, "a project already has the slug `first`: use another one");

    s.archive_project(&USER, "first", 3).unwrap();
    let Err(Error::Conflict(sentence)) = s.create_project(&USER, &again("third", "/srv/one"), 4)
    else {
        panic!("the repository of an archived project");
    };
    assert!(
        sentence.contains("`first`") && sentence.ends_with("wzdr project unarchive first`"),
        "{sentence}"
    );
}

#[test]
fn a_project_is_described_and_moved_between_statuses() {
    let s = store();
    project(&s, "demo", "Demo", "/srv/demo");
    let patch = ProjectPatch {
        merge_mode: None,
        name: None,
        main_branch: None,
        verify_cmd: None,
        description: Some("An app".into()),
        status: Some(ProjectStatus::Scoping),
    };
    let lead = s.update_project(&Actor::Lead, "demo", &patch, 2).unwrap();
    assert_eq!((lead.description.as_str(), lead.status), ("An app", ProjectStatus::Scoping));
    let event = s
        .events_after(0, 100)
        .unwrap()
        .into_iter()
        .rev()
        .find(|e| e.kind == "project.updated")
        .unwrap();
    assert_eq!(event.data["status"]["to"], "scoping");
    assert_eq!(event.data["description"]["to"], "An app");
    // An unknown project is a 404 whoever asks (the rule judges after the read).
    let agent = Actor::Agent {
        role: "w".into(),
        instance: 1,
        run: 1,
        card: 1,
        kind: wzdr_core::model::RunKind::Work,
        harness: "claude-code".into(),
    };
    assert!(matches!(s.update_project(&agent, "nope", &patch, 3), Err(Error::NotFound(_))));
}
