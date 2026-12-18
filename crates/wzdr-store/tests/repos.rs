//! A project's repositories more: added, changed, removed, and who may (plan I3 §7.3).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::error::Error;
use wzdr_core::model::{Actor, NewCard, NewProject, NewRepository, RepositoryPatch, Status};
use wzdr_core::rules::MAX_REPOS;
use wzdr_store::Store;

const USER: Actor = Actor::Human;

fn store() -> Store {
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

fn add(path: &str) -> NewRepository {
    NewRepository { path: path.into(), name: None, main_branch: None, verify_cmd: None }
}

fn card(store: &Store, repo: Option<&str>) -> i64 {
    let new = NewCard {
        project: "demo".into(),
        title: "A card".into(),
        description: String::new(),
        status: Some(Status::Todo),
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    store.create_card_on(&USER, &new, repo, 2).unwrap().id
}

fn kinds(store: &Store) -> Vec<String> {
    store.events_after(0, 1000).unwrap().into_iter().map(|e| e.kind).collect()
}

#[test]
fn t4_a_repository_added_is_listed_by_name_and_journaled() {
    let s = store();
    let web = s.add_repo(&USER, "demo", &add("/srv/Web_App"), 5).unwrap();
    assert_eq!((web.name.as_str(), web.main_branch.as_str()), ("web-app", "main"));
    assert_eq!(web.verify_cmd, None);
    let api = NewRepository {
        name: Some("api".into()),
        main_branch: Some("trunk".into()),
        verify_cmd: Some("make test".into()),
        ..add("/srv/backend")
    };
    s.add_repo(&USER, "demo", &api, 6).unwrap();
    let names: Vec<String> = s.repos("demo").unwrap().into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["api", "web-app"], "by name");
    assert_eq!(s.repo("demo", "api").unwrap().verify_cmd.as_deref(), Some("make test"));
    assert!(s.repos("other").unwrap().is_empty());
    assert_eq!(kinds(&s).iter().filter(|k| *k == "project.repo_added").count(), 2);
    assert!(matches!(s.repo("demo", "nope"), Err(Error::NotFound(_))));
    assert!(matches!(s.repos("nobody"), Err(Error::NotFound(_))));
}

#[test]
fn t4_a_repository_is_one_projects_whichever_table_holds_it() {
    let s = store();
    s.add_repo(&USER, "demo", &add("/srv/web"), 5).unwrap();

    // The same path for another project: a conflict that names the first.
    let Err(Error::Conflict(sentence)) = s.add_repo(&USER, "other", &add("/srv/web"), 6) else {
        panic!("a conflict");
    };
    assert!(sentence.contains("`demo`"), "{sentence}");
    // A path that is a project's own, in the same project or another.
    for slug in ["demo", "other"] {
        let Err(Error::Conflict(sentence)) = s.add_repo(&USER, slug, &add("/srv/other"), 6) else {
            panic!("a conflict for {slug}");
        };
        assert!(sentence.contains("`other`"), "{sentence}");
    }
    // A new project on the path of a repository more.
    let new = NewProject {
        slug: "third".into(),
        name: "third".into(),
        repo: "/srv/web".into(),
        main_branch: None,
        verify_cmd: None,
    };
    let Err(Error::Conflict(sentence)) = s.create_project(&USER, &new, 7) else {
        panic!("a conflict");
    };
    assert!(sentence.contains("`demo`"), "{sentence}");
    // Nothing was written by the refusals.
    assert_eq!(s.repos("demo").unwrap().len(), 1);
    assert_eq!(s.projects().unwrap().len(), 2);
}

#[test]
fn t4_a_repository_of_an_archived_project_is_still_taken() {
    let s = store();
    s.add_repo(&USER, "demo", &add("/srv/web"), 5).unwrap();
    s.archive_project(&USER, "demo", 6).unwrap();
    let Err(Error::Conflict(sentence)) = s.add_repo(&USER, "other", &add("/srv/web"), 7) else {
        panic!("a conflict");
    };
    assert!(sentence.contains("wzdr project unarchive demo"), "{sentence}");
}

#[test]
fn t4_the_names_and_the_count_are_the_rules() {
    let s = store();
    for i in 0..MAX_REPOS {
        s.add_repo(&USER, "demo", &add(&format!("/srv/r{i}")), 5).unwrap();
    }
    assert!(matches!(s.add_repo(&USER, "demo", &add("/srv/more"), 6), Err(Error::Invalid(_))));
    let s = store();
    s.add_repo(&USER, "demo", &add("/srv/web"), 5).unwrap();
    assert!(matches!(
        s.add_repo(&USER, "demo", &add("/elsewhere/web"), 6),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        s.add_repo(&Actor::Lead, "demo", &add("/srv/x"), 6),
        Err(Error::Forbidden(_))
    ));
    assert!(matches!(s.add_repo(&USER, "nobody", &add("/srv/x"), 6), Err(Error::NotFound(_))));
}

#[test]
fn t5_a_patch_changes_the_branch_and_the_command() {
    let s = store();
    s.add_repo(&USER, "demo", &add("/srv/web"), 5).unwrap();
    let patch =
        RepositoryPatch { main_branch: Some("trunk".into()), verify_cmd: Some("npm t".into()) };
    let changed = s.update_repo(&USER, "demo", "web", &patch, 6).unwrap();
    assert_eq!(
        (changed.main_branch.as_str(), changed.verify_cmd.as_deref()),
        ("trunk", Some("npm t"))
    );
    let event =
        s.events_after(0, 100).unwrap().into_iter().rfind(|e| e.kind == "project.repo_updated");
    let data = event.unwrap().data;
    assert_eq!(data["main_branch"]["from"], "main");
    assert_eq!(data["main_branch"]["to"], "trunk");
    assert_eq!(data["verify_cmd"]["to"], "npm t");
    assert_eq!(data["name"], "web");

    let clear = RepositoryPatch { main_branch: None, verify_cmd: Some(String::new()) };
    assert_eq!(s.update_repo(&USER, "demo", "web", &clear, 7).unwrap().verify_cmd, None);
    // Nothing changes, nothing is journaled.
    let before = kinds(&s).len();
    s.update_repo(&USER, "demo", "web", &clear, 8).unwrap();
    assert_eq!(kinds(&s).len(), before);

    assert!(matches!(
        s.update_repo(&Actor::Lead, "demo", "web", &clear, 9),
        Err(Error::Forbidden(_))
    ));
    assert!(matches!(s.update_repo(&USER, "demo", "nope", &clear, 9), Err(Error::NotFound(_))));
}

#[test]
fn t5_a_removal_waits_for_the_last_card_of_the_repository() {
    let s = store();
    s.add_repo(&USER, "demo", &add("/srv/web"), 5).unwrap();
    s.add_repo(&USER, "demo", &add("/srv/api"), 5).unwrap();
    let id = card(&s, Some("web"));
    let Err(Error::Conflict(sentence)) = s.remove_repo(&USER, "demo", "web", 6) else {
        panic!("a conflict");
    };
    assert!(sentence.contains("1 card"), "{sentence}");
    // An archived card counts too.
    s.move_card(&USER, id, Status::Backlog, None, None, 7).unwrap();
    s.archive_card(&USER, id, 8).unwrap();
    assert!(matches!(s.remove_repo(&USER, "demo", "web", 9), Err(Error::Conflict(_))));
    assert!(matches!(s.remove_repo(&Actor::Lead, "demo", "api", 9), Err(Error::Forbidden(_))));

    let left = s.remove_repo(&USER, "demo", "api", 10).unwrap();
    assert_eq!(left.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["web"]);
    assert!(kinds(&s).contains(&"project.repo_removed".to_owned()));
    // The path is free again, for another project.
    s.add_repo(&USER, "other", &add("/srv/api"), 11).unwrap();
}
