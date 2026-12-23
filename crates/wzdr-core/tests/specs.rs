//! The rule of a project's specification (plan I3 §8).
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

fn project(spec_version: u32) -> Project {
    Project {
        merge_mode: Default::default(),
        id: 1,
        slug: "demo".into(),
        name: "demo".into(),
        repo: "/srv/demo".into(),
        main_branch: "main".into(),
        verify_cmd: None,
        created_at: 0,
        archived_at: None,
        description: String::new(),
        status: ProjectStatus::Active,
        spec_version,
        builds_on: Vec::new(),
        used_by: Vec::new(),
    }
}

fn new(text: &str, base: u32, note: &str) -> NewSpec {
    NewSpec { text: text.into(), base_version: base, note: note.into() }
}

#[test]
fn t01_check_spec_judges_the_actor_then_the_state_then_the_content() {
    let ok = new("# Spec", 2, "");
    assert!(matches!(check_spec(&agent(), &project(2), &ok), Err(Error::Forbidden(_))));
    assert!(check_spec(&Actor::Human, &project(2), &ok).is_ok());
    assert!(check_spec(&Actor::Lead, &project(2), &ok).is_ok());

    let mut archived = project(2);
    archived.archived_at = Some(5);
    assert!(matches!(check_spec(&Actor::Human, &archived, &ok), Err(Error::Conflict(_))));

    // A stale base: 409, and the sentence holds both numbers.
    match check_spec(&Actor::Human, &project(3), &new("x", 1, "")) {
        Err(Error::Conflict(sentence)) => {
            assert!(sentence.contains("version 1"), "{sentence}");
            assert!(sentence.contains("version 3"), "{sentence}");
        }
        other => panic!("{other:?}"),
    }

    let long = "a".repeat(MAX_SPEC + 1);
    assert!(matches!(
        check_spec(&Actor::Human, &project(0), &new(&long, 0, "")),
        Err(Error::Invalid(_))
    ));
    let at_the_limit = "a".repeat(MAX_SPEC);
    assert!(check_spec(&Actor::Human, &project(0), &new(&at_the_limit, 0, "")).is_ok());
    // The text is trimmed at its end: trailing spaces do not count against the limit.
    let padded = format!("{at_the_limit}   \n");
    assert!(check_spec(&Actor::Human, &project(0), &new(&padded, 0, "")).is_ok());

    assert!(matches!(
        check_spec(&Actor::Human, &project(0), &new("x", 0, "two\nlines")),
        Err(Error::Invalid(_))
    ));
    let long_note = "n".repeat(MAX_REASON + 1);
    assert!(matches!(
        check_spec(&Actor::Human, &project(0), &new("x", 0, &long_note)),
        Err(Error::Invalid(_))
    ));
    // The state comes before the content: a stale base on a too long text is a 409.
    assert!(matches!(
        check_spec(&Actor::Human, &project(3), &new(&long, 1, "")),
        Err(Error::Conflict(_))
    ));
}
