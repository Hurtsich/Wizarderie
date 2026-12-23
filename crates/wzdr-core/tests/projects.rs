//! What a project says of itself, and its links (plan I3 §7), as tables.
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

fn project(id: ProjectId, slug: &str) -> Project {
    Project {
        merge_mode: Default::default(),
        id,
        slug: slug.into(),
        name: slug.into(),
        repo: format!("/srv/{slug}"),
        main_branch: "main".into(),
        verify_cmd: None,
        created_at: 0,
        archived_at: None,
        description: String::new(),
        status: ProjectStatus::Active,
        spec_version: 0,
        builds_on: Vec::new(),
        used_by: Vec::new(),
    }
}

fn patch() -> ProjectPatch {
    ProjectPatch {
        merge_mode: None,
        name: None,
        main_branch: None,
        verify_cmd: None,
        description: None,
        status: None,
    }
}

#[derive(Debug, PartialEq)]
enum Out {
    Ok,
    Forbidden,
    Invalid,
    Conflict,
}

fn out(result: Result<(), Error>) -> Out {
    match result {
        Ok(()) => Out::Ok,
        Err(Error::Forbidden(_)) => Out::Forbidden,
        Err(Error::Invalid(_)) => Out::Invalid,
        Err(Error::Conflict(_)) => Out::Conflict,
        Err(other) => panic!("{other:?}"),
    }
}

#[test]
fn t2_who_changes_what_of_a_project() {
    let active = project(1, "demo");
    let mut done = project(1, "demo");
    done.status = ProjectStatus::Done;
    let mut archived = project(1, "demo");
    archived.archived_at = Some(3);
    let described = |text: &str| ProjectPatch { description: Some(text.into()), ..patch() };
    let moved = |to| ProjectPatch { status: Some(to), ..patch() };
    let one_line_too_long = "x".repeat(MAX_SUMMARY + 1);
    type Row<'a> = (&'a str, Actor, &'a Project, ProjectPatch, Out);
    let table: Vec<Row> = vec![
        (
            "user: name",
            Actor::Human,
            &active,
            ProjectPatch { name: Some("n".into()), ..patch() },
            Out::Ok,
        ),
        (
            "user: branch",
            Actor::Human,
            &active,
            ProjectPatch { main_branch: Some("b".into()), ..patch() },
            Out::Ok,
        ),
        ("user: done", Actor::Human, &active, moved(ProjectStatus::Done), Out::Ok),
        ("user: out of done", Actor::Human, &done, moved(ProjectStatus::Active), Out::Ok),
        ("lead: description", Actor::Lead, &active, described("one line"), Out::Ok),
        ("lead: scoping", Actor::Lead, &active, moved(ProjectStatus::Scoping), Out::Ok),
        ("lead: back to active", Actor::Lead, &active, moved(ProjectStatus::Active), Out::Ok),
        (
            "lead: name",
            Actor::Lead,
            &active,
            ProjectPatch { name: Some("n".into()), ..patch() },
            Out::Forbidden,
        ),
        (
            "lead: check command",
            Actor::Lead,
            &active,
            ProjectPatch { verify_cmd: Some("c".into()), ..patch() },
            Out::Forbidden,
        ),
        ("lead: done", Actor::Lead, &active, moved(ProjectStatus::Done), Out::Forbidden),
        ("lead: out of done", Actor::Lead, &done, moved(ProjectStatus::Active), Out::Forbidden),
        ("agent: description", agent(), &active, described("x"), Out::Forbidden),
        ("system: description", Actor::System, &active, described("x"), Out::Forbidden),
        (
            "user: 201 characters",
            Actor::Human,
            &active,
            described(&one_line_too_long),
            Out::Invalid,
        ),
        ("user: two lines", Actor::Human, &active, described("a\nb"), Out::Invalid),
        (
            "user: 200 characters",
            Actor::Human,
            &active,
            described(&"x".repeat(MAX_SUMMARY)),
            Out::Ok,
        ),
        ("user: archived", Actor::Human, &archived, described("x"), Out::Conflict),
        ("lead: archived", Actor::Lead, &archived, described("x"), Out::Conflict),
        ("agent: archived (actor first)", agent(), &archived, described("x"), Out::Forbidden),
    ];
    for (what, actor, project, patch, expected) in table {
        assert_eq!(out(check_project_patch(&actor, project, &patch)), expected, "{what}");
    }
}

#[test]
fn t3_a_link_between_projects() {
    let (a, b, c, d) = (project(1, "a"), project(2, "b"), project(3, "c"), project(4, "d"));
    let mut archived = project(5, "e");
    archived.archived_at = Some(1);
    let none: Vec<(ProjectId, ProjectId)> = Vec::new();
    // b builds on a; c builds on b.
    let chain = [(2, 1), (3, 2)];
    let full: Vec<(ProjectId, ProjectId)> = (10..10 + MAX_LINKS as i64).map(|to| (4, to)).collect();
    type Row<'a> = (&'a str, Actor, &'a Project, &'a Project, &'a [(ProjectId, ProjectId)], Out);
    let table: Vec<Row> = vec![
        ("the lead links", Actor::Lead, &a, &b, &none, Out::Ok),
        ("the user links", Actor::Human, &a, &b, &none, Out::Ok),
        ("an agent", agent(), &a, &b, &none, Out::Forbidden),
        ("itself", Actor::Human, &a, &a, &none, Out::Invalid),
        ("a direct cycle", Actor::Human, &a, &b, &chain[..1], Out::Invalid),
        ("a cycle through two others", Actor::Human, &a, &c, &chain, Out::Invalid),
        ("the same link", Actor::Human, &b, &a, &chain[..1], Out::Conflict),
        ("an archived end (to)", Actor::Human, &a, &archived, &none, Out::Conflict),
        ("an archived end (from)", Actor::Human, &archived, &a, &none, Out::Conflict),
        ("the seventeenth", Actor::Human, &d, &a, &full, Out::Invalid),
        ("a diamond is not a cycle", Actor::Human, &c, &a, &chain[..1], Out::Ok),
    ];
    for (what, actor, from, to, edges, expected) in table {
        assert_eq!(out(check_link(&actor, from, to, edges)), expected, "{what}");
    }
    assert_eq!(out(check_unlink(&Actor::Lead, &a)), Out::Ok);
    assert_eq!(out(check_unlink(&agent(), &a)), Out::Forbidden);
}

/// The user alone switches how a project merges, and not under a card that waits.
#[test]
fn t02_who_switches_the_way_a_project_merges() {
    let local = project(1, "demo");
    let switch = ProjectPatch { merge_mode: Some(MergeMode::PullRequest), ..patch() };
    assert_eq!(out(check_project_patch(&Actor::Human, &local, &switch)), Out::Ok);
    for actor in [Actor::Lead, agent(), Actor::System] {
        assert_eq!(out(check_project_patch(&actor, &local, &switch)), Out::Forbidden);
    }
    assert_eq!(out(check_merge_switch(&local, &switch, 0)), Out::Ok);
    assert_eq!(out(check_merge_switch(&local, &switch, 1)), Out::Conflict);
    // What changes nothing is not a switch.
    let same = ProjectPatch { merge_mode: Some(MergeMode::Local), ..patch() };
    assert_eq!(out(check_merge_switch(&local, &same, 1)), Out::Ok);
    assert_eq!(out(check_merge_switch(&local, &patch(), 1)), Out::Ok);
}
