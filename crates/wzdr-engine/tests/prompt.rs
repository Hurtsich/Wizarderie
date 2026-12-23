#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The first message of a session.

use wzdr_core::model::{
    Card, Comment, Duty, Network, Priority, Role, RunKind, SandboxMode, Status,
};
use wzdr_engine::{ContextFile, SkillRef, first_message, skills_section};

fn card() -> Card {
    Card {
        pull_request: None,
        id: 42,
        project_id: 1,
        parent_id: None,
        title: "Add the flag".into(),
        description: "A `--quiet` flag.".into(),
        status: Status::InProgress,
        position: 1.0,
        priority: Priority::Medium,
        assignee: Some("worker".into()),
        reviewer: None,
        review_state: None,
        reviewed_by: None,
        reviewed_harness: None,
        approved_sha: None,
        validated_by: None,
        validated_at: None,
        validated_sha: None,
        delegated: false,
        returned_cause: None,
        frozen: None,
        proposal: None,
        gesture_for: None,
        entry_seq: 1,
        entered_at: 1,
        rework_rounds: 0,
        merged_sha: None,
        merged_at: None,
        created_by: "user".into(),
        created_at: 1,
        updated_at: 1,
        archived_at: None,
        repo: None,
    }
}

fn role(duty: Duty) -> Role {
    Role {
        name: "worker".into(),
        duty,
        harness: "script".into(),
        model: None,
        effort: None,
        prompt: String::new(),
        skills: Vec::new(),
        max_instances: 1,
        network: Network::Host,
        sandbox: SandboxMode::Enforced,
        builtin: true,
        active: true,
    }
}

#[test]
fn t46_a_sessions_prompt_names_the_ways_of_asking() {
    let text = first_message(&card(), &[], &role(Duty::Work), RunKind::Work, &[], &[], None);
    for held in [
        "`wzdr request ask 42 --source <file> --freeze`",
        "`wzdr request ask 42 <text> --kind decision|validation --option <label>... --recommend <n> --freeze`",
        "`wzdr gesture 42 <title> -d <text> --freeze`",
        "`wzdr request applied <id> -m <note>`",
        "`asking` skill",
    ] {
        assert!(text.contains(held), "missing {held:?} in:\n{text}");
    }
}

#[test]
fn t17_the_first_message_holds_the_card_its_comments_the_commands_and_the_skills() {
    let comment = Comment {
        id: 1,
        card_id: 42,
        author: "lead".into(),
        run_id: None,
        body: "Keep the default.".into(),
        created_at: 2,
    };
    let skills = [
        SkillRef {
            name: "board".into(),
            path: "/c/skills/board/SKILL.md".into(),
            read: "always".into(),
        },
        SkillRef {
            name: "handing-over".into(),
            path: "/c/skills/handing-over/SKILL.md".into(),
            read: "when ready to hand over".into(),
        },
    ];
    let text =
        first_message(&card(), &[comment], &role(Duty::Work), RunKind::Work, &skills, &[], None);
    for held in [
        "the `worker` role, working on card #42: Add the flag",
        "A `--quiet` flag.",
        "**lead**: Keep the default.",
        "`wzdr card comment 42 -`",
        "`wzdr card move 42 review`",
        "`wzdr request ask 42",
        "- board: `/c/skills/board/SKILL.md`. Read it now, before you start.",
        "`/c/skills/handing-over/SKILL.md`. Read it when ready to hand over, not before.",
    ] {
        assert!(text.contains(held), "missing {held:?} in:\n{text}");
    }
    assert!(!text.contains("card review"), "{text}");
    assert!(!text.contains("Since your last session"), "{text}");

    let text = first_message(
        &card(),
        &[],
        &role(Duty::Review),
        RunKind::Review,
        &[],
        &[],
        Some("The run ended: the server stopped."),
    );
    assert!(text.contains("reviewing card #42"), "{text}");
    assert!(text.contains("`wzdr card review 42 approve|changes -m <text>`"), "{text}");
    assert!(!text.contains("card move"), "{text}");
    assert!(
        text.contains("## Since your last session\n\nThe run ended: the server stopped.\n"),
        "{text}"
    );
}

#[test]
fn t12_a_context_file_has_its_section_before_the_skills_and_none_otherwise() {
    let skills = [SkillRef {
        name: "board".into(),
        path: "/c/skills/board/SKILL.md".into(),
        read: "always".into(),
    }];
    let file = ContextFile {
        what: "The project's specification, version 3".into(),
        path: "/c/spec.md".into(),
        read: "when the card refers to it, or when two readings of the card are possible".into(),
    };
    let text = first_message(
        &card(),
        &[],
        &role(Duty::Work),
        RunKind::Work,
        &skills,
        std::slice::from_ref(&file),
        None,
    );
    let line = "- The project's specification, version 3: `/c/spec.md`. Read it when the card \
                refers to it, or when two readings of the card are possible.";
    assert!(text.contains(&format!("## Context\n\n{line}\n")), "{text}");
    let (context, skills_at) = (text.find("## Context").unwrap(), text.find("## Skills").unwrap());
    assert!(context < skills_at, "{text}");

    let text = first_message(&card(), &[], &role(Duty::Work), RunKind::Work, &skills, &[], None);
    assert!(!text.contains("## Context"), "{text}");
}

#[test]
fn t03_the_skills_section_is_what_the_first_message_holds_under_skills() {
    let skills = vec![
        SkillRef { name: "board".into(), path: "/c/board/SKILL.md".into(), read: "always".into() },
        SkillRef {
            name: "asking".into(),
            path: "/c/asking/SKILL.md".into(),
            read: "when you need the user".into(),
        },
    ];
    let text = first_message(&card(), &[], &role(Duty::Work), RunKind::Work, &skills, &[], None);
    let section = skills_section(&skills);
    let (_, under) = text.split_once("## Skills\n\n").unwrap();
    assert_eq!(under, section);
    assert_eq!(section.lines().count(), 2, "{section}");
    // None: no heading, no section.
    assert_eq!(skills_section(&[]), "");
    let text = first_message(&card(), &[], &role(Duty::Work), RunKind::Work, &[], &[], None);
    assert!(!text.contains("## Skills"), "{text}");
}
