//! A project of several repositories: who adds one, what a name is, when a card may change its
//! repository (plan I3 §7.3).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::error::Error;
use wzdr_core::model::*;
use wzdr_core::rules::*;

fn agent() -> Actor {
    Actor::Agent {
        role: "worker".into(),
        instance: 1,
        run: 5,
        card: 12,
        kind: RunKind::Work,
        harness: "claude-code".into(),
    }
}

fn project(archived: bool) -> Project {
    Project {
        merge_mode: Default::default(),
        id: 1,
        slug: "demo".into(),
        name: "demo".into(),
        repo: "/srv/demo".into(),
        main_branch: "main".into(),
        verify_cmd: None,
        created_at: 0,
        archived_at: archived.then_some(3),
        description: String::new(),
        status: ProjectStatus::Active,
        spec_version: 0,
        builds_on: Vec::new(),
        used_by: Vec::new(),
    }
}

fn held(names: &[&str]) -> Vec<Repository> {
    names
        .iter()
        .map(|name| Repository {
            name: (*name).into(),
            path: format!("/srv/{name}"),
            main_branch: "main".into(),
            verify_cmd: None,
        })
        .collect()
}

fn status(result: Result<(), Error>) -> u16 {
    match result {
        Ok(()) => 200,
        Err(Error::Invalid(_)) => 400,
        Err(Error::Forbidden(_)) => 403,
        Err(Error::Conflict(_)) => 409,
        Err(other) => panic!("{other:?}"),
    }
}

#[test]
fn t2_who_adds_a_repository_and_under_which_name() {
    let open = project(false);
    let archived = project(true);
    let web = held(&["web"]);
    let sixteen: Vec<String> = (0..MAX_REPOS).map(|i| format!("r{i}")).collect();
    let sixteen = held(&sixteen.iter().map(String::as_str).collect::<Vec<_>>());
    let long = "a".repeat(MAX_REPO_NAME + 1);
    let fits = "a".repeat(MAX_REPO_NAME);
    type Row<'a> = (&'a str, Actor, &'a Project, &'a str, &'a [Repository], u16);
    let table: Vec<Row> = vec![
        ("the user", Actor::Human, &open, "api", &web, 200),
        ("the lead", Actor::Lead, &open, "api", &web, 403),
        ("an agent", agent(), &open, "api", &web, 403),
        ("an archived project", Actor::Human, &archived, "api", &web, 409),
        ("no name", Actor::Human, &open, "", &web, 400),
        ("a capital", Actor::Human, &open, "Api", &web, 400),
        ("a space", Actor::Human, &open, "my api", &web, 400),
        ("forty-one characters", Actor::Human, &open, &long, &web, 400),
        ("forty characters", Actor::Human, &open, &fits, &web, 200),
        ("a name in use", Actor::Human, &open, "web", &web, 409),
        ("the seventeenth", Actor::Human, &open, "api", &sixteen, 400),
        ("the lead, on an archived project", Actor::Lead, &archived, "api", &web, 403),
    ];
    for (what, actor, project, name, held, expected) in table {
        assert_eq!(status(check_repo_add(&actor, project, name, held)), expected, "{what}");
    }
    assert_eq!(MAX_REPOS, 16);
}

#[test]
fn t2_a_repository_is_changed_by_the_user_alone() {
    assert_eq!(status(check_repo_change(&Actor::Human, &project(false))), 200);
    assert_eq!(status(check_repo_change(&Actor::Lead, &project(false))), 403);
    assert_eq!(status(check_repo_change(&agent(), &project(false))), 403);
    assert_eq!(status(check_repo_change(&Actor::Human, &project(true))), 409);
}

#[test]
fn t2_a_folders_name_becomes_a_repositorys() {
    assert_eq!(repo_name("/r/Shop-API"), "shop-api");
    assert_eq!(repo_name("/r/my_service.v2/"), "my-service-v2");
    assert_eq!(repo_name("/r/---"), "repo");
    assert_eq!(repo_name("/r/Épicerie d’été"), "epicerie-d-ete");
    assert_eq!(repo_name("/r/Cœur_Straße.v2"), "coeur-strasse-v2");
    assert_eq!(repo_name("/r/日本"), "repo");
    // The cut counts plain letters.
    assert_eq!(repo_name(&format!("/r/{}", "œ".repeat(30))), "oe".repeat(20));
    assert_eq!(repo_name("/"), "repo");
    let long = format!("/r/{}", "ab-".repeat(30));
    let name = repo_name(&long);
    assert!(name.chars().count() <= MAX_REPO_NAME && !name.ends_with('-'), "{name}");
}

fn card(repo: Option<&str>) -> Card {
    let mut card = serde_json::from_value::<Card>(serde_json::json!({
        "id": 9, "project_id": 1, "parent_id": null, "title": "t", "description": "",
        "status": "todo", "position": 1.0, "priority": "medium", "assignee": null,
        "reviewer": null, "review_state": null, "reviewed_by": null, "reviewed_harness": null,
        "approved_sha": null, "validated_by": null, "validated_at": null, "validated_sha": null,
        "delegated": false, "returned_cause": null, "frozen": null, "proposal": null,
        "gesture_for": null, "entry_seq": 0, "entered_at": 0, "rework_rounds": 0,
        "merged_sha": null, "merged_at": null, "created_by": "user", "created_at": 0,
        "updated_at": 0, "archived_at": null, "repo": null
    }))
    .unwrap();
    card.repo = repo.map(str::to_owned);
    card
}

#[test]
fn t3_a_card_changes_repository_only_before_it_has_run() {
    assert_eq!(status(check_card_repo(&card(Some("web")), false)), 200);
    assert_eq!(status(check_card_repo(&card(None), false)), 200);
    let Err(Error::Conflict(sentence)) = check_card_repo(&card(Some("web")), true) else {
        panic!("a card that has run is refused");
    };
    assert!(sentence.contains("card 9") && sentence.contains("`web`"), "{sentence}");
    let Err(Error::Conflict(sentence)) = check_card_repo(&card(None), true) else {
        panic!("a card that has run is refused");
    };
    assert!(sentence.contains("card 9") && sentence.contains("own repository"), "{sentence}");
}

#[test]
fn a_projects_name_becomes_its_slug() {
    let cases: Vec<(String, String)> =
        serde_json::from_str(include_str!("fixtures/project-slugs.json")).unwrap();
    for (name, slug) in cases {
        assert_eq!(project_slug(&name), slug, "{name}");
    }
}
