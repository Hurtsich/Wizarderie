#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The installation of the skills, and what a start of the engine does with it.

mod support;

use sha2::{Digest, Sha256};
use support::Rig;
use wzdr_core::model::{NewRequest, RequestKind, RunKind, Status};
use wzdr_core::rules::form_problems;
use wzdr_engine::{lead_prompt, role_prompt, sync};

const SKILLS: [&str; 5] = [
    "asking/SKILL.md",
    "board/SKILL.md",
    "git-in-a-card/SKILL.md",
    "handing-over/SKILL.md",
    "reviewing/SKILL.md",
];

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list
}

#[test]
fn t18_an_upgrade_replaces_what_was_not_edited_and_keeps_what_was() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("skills");

    let report = sync(home.path(), "1").unwrap();
    assert_eq!(sorted(report.written), SKILLS);
    assert!(report.replaced.is_empty() && report.kept.is_empty());
    assert!(!dir.join("roles").exists() && !dir.join("lead").exists());

    // As an older version would have left them: `board` untouched, `reviewing` edited since.
    let manifest_path = dir.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    let digest =
        |text: &str| Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect::<String>();
    manifest["files"]["board/SKILL.md"] = digest("old board").into();
    manifest["files"]["reviewing/SKILL.md"] = digest("old reviewing").into();
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    let new = std::fs::read_to_string(dir.join("reviewing/SKILL.md")).unwrap();
    std::fs::write(dir.join("board/SKILL.md"), "old board").unwrap();
    std::fs::write(dir.join("reviewing/SKILL.md"), "my reviewing").unwrap();

    let report = sync(home.path(), "2").unwrap();
    assert_eq!(report.replaced, ["board/SKILL.md"]);
    assert_eq!(report.kept, ["reviewing/SKILL.md"]);
    assert!(report.written.is_empty());
    assert!(std::fs::read_to_string(dir.join("board/SKILL.md")).unwrap().starts_with("---"));
    assert_eq!(std::fs::read_to_string(dir.join("reviewing/SKILL.md")).unwrap(), "my reviewing");
    assert_eq!(std::fs::read_to_string(dir.join("reviewing/SKILL.md.new")).unwrap(), new);

    assert!(role_prompt("worker").is_some() && role_prompt("somebody").is_none());
    assert!(lead_prompt().contains("wzdr wait"));
}

/// The lead's line on validating asks the board (`wzdr why`), not a copy of the delegation's words.
#[test]
fn t49_the_lead_prompt_validates_by_the_reason_the_board_gives() {
    let prompt = lead_prompt();
    assert!(prompt.contains("wzdr wait"), "{prompt}");
    let line = prompt
        .lines()
        .find(|line| line.starts_with("- Validate"))
        .expect("the lead's line on validating");
    assert!(line.contains("`wzdr why <id>`"), "{line}");
    assert!(!line.contains("only when delegation is on"), "{line}");
    assert!(!prompt.contains("only when delegation is on"), "{prompt}");
}

/// The source JSON the `asking` skill teaches: every block is a request the board accepts.
#[test]
fn t48_the_json_of_the_asking_skill_is_a_request_the_board_accepts() {
    let text = include_str!("../../../skills/asking/SKILL.md");
    let mut blocks = Vec::new();
    let mut open: Option<String> = None;
    for line in text.lines() {
        match (&mut open, line.trim_end()) {
            (None, "```json") => open = Some(String::new()),
            (Some(_), "```") => blocks.push(open.take().unwrap()),
            (Some(block), _) => {
                block.push_str(line);
                block.push('\n');
            }
            (None, _) => {}
        }
    }
    assert!(open.is_none(), "an unclosed block");
    assert_eq!(blocks.len(), 3, "a decision, a trial and a validation");
    let mut kinds = Vec::new();
    for block in &blocks {
        let new: NewRequest =
            serde_json::from_str(block).unwrap_or_else(|e| panic!("{e}: {block}"));
        let problems = form_problems(&new);
        assert!(problems.is_empty(), "{problems:?} in {block}");
        kinds.push(new.kind);
    }
    assert_eq!(kinds, [RequestKind::Decision, RequestKind::Trial, RequestKind::Validation]);
    assert!(text.lines().count() < 120, "{} lines", text.lines().count());
}

/// The front-matter of the skill is read, and a work run and a review run both receive it.
#[tokio::test(flavor = "multi_thread")]
async fn t47_a_work_run_and_a_review_run_both_receive_the_asking_skill() {
    let text = include_str!("../../../skills/asking/SKILL.md");
    assert!(text.starts_with("---\nname: asking\n"), "{text}");
    assert!(text.contains("\nduty: any\n"), "{text}");
    assert!(text.contains("\nread: when you need the user: a choice, a trial, a look, or something only a human can do\n"));

    let rig = Rig::new();
    sync(&rig.home, "0").unwrap();
    let card = rig.card_in(Status::Todo, "qc");
    rig.harness.then(
        card,
        "started; echo y > made && git add made && git commit -qm made; read go; turn; hold",
    );
    rig.harness.then(card, "started; hold");
    let engine = rig.start();

    let work = rig.run(card, 0).await;
    let launch = support::wait("the work launch", || rig.harness.launched(work.id).pop()).await;
    assert!(launch.context_dir.join("skills/asking/SKILL.md").is_file());
    assert!(launch.first_message.contains("asking/SKILL.md"), "{}", launch.first_message);

    rig.deliver(&work);
    support::send(&engine, work.id, "go").await;
    let review = rig.run(card, 1).await;
    assert_eq!(review.kind, RunKind::Review);
    let launch = support::wait("the review launch", || rig.harness.launched(review.id).pop()).await;
    assert!(launch.context_dir.join("skills/asking/SKILL.md").is_file());
    assert!(launch.first_message.contains("asking/SKILL.md"), "{}", launch.first_message);
    engine.shutdown().await;
}

/// Not one of the numbered: the start of the engine gives the built-in roles their prompt, journals a
/// kept skill, and names only the skills of the run's duty.
#[tokio::test(flavor = "multi_thread")]
async fn the_start_seeds_the_roles_and_says_what_was_kept() {
    let rig = Rig::new();
    sync(&rig.home, "0").unwrap();
    let manifest = rig.home.join("skills/manifest.json");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["files"]["board/SKILL.md"] = "0".into();
    std::fs::write(&manifest, value.to_string()).unwrap();
    std::fs::write(rig.home.join("skills/board/SKILL.md"), "---\nduty: any\n---\nmine\n").unwrap();

    let card = rig.card();
    rig.harness.then(card, "started; sleep 600");
    let engine = rig.start();

    let events = rig.store.events_after(0, usize::MAX).unwrap();
    let synced = events.iter().find(|e| e.kind == "skills.synced").unwrap();
    assert_eq!(synced.data["kept"], serde_json::json!(["board/SKILL.md"]));
    for role in rig.store.roles().unwrap() {
        assert_eq!(role.prompt, role_prompt(&role.name).unwrap(), "{}", role.name);
    }
    let run = rig.run(card, 0).await;
    let launch = support::wait("the launch", || rig.harness.launched(run.id).pop()).await;
    let context = launch.context_dir.join("skills");
    assert_eq!(
        std::fs::read_to_string(context.join("board/SKILL.md")).unwrap(),
        "---\nduty: any\n---\nmine\n"
    );
    assert!(context.join("handing-over/SKILL.md").is_file());
    assert!(!context.join("reviewing").exists(), "a skill of the other duty");
    assert!(launch.first_message.contains("handing-over/SKILL.md"));
    assert!(!launch.first_message.contains("reviewing/SKILL.md"));
    assert_eq!(launch.role.prompt, role_prompt("worker").unwrap());
    engine.shutdown().await;
}

#[test]
fn t01_the_lead_prompt_names_spec_setup_and_watch() {
    let prompt = lead_prompt();
    assert!(prompt.contains("wzdr project spec"), "{prompt}");
    assert!(prompt.contains("wzdr project set"), "{prompt}");
    assert!(prompt.contains("wzdr setup --status"), "{prompt}");
    assert!(prompt.contains("wzdr wait"), "{prompt}");
    assert!(prompt.contains("wzdr inbox"), "{prompt}");
    let lower = prompt.to_ascii_lowercase();
    assert!(!lower.contains("stop hook"), "{prompt}");
    assert!(!lower.contains("wzdr lead hook"), "{prompt}");
}

/// C43: the lead is told what a card's repository is; so is an agent, in the board's skill; both stay small.
#[test]
fn t08_the_texts_say_what_a_cards_repository_is_and_hold_their_sizes() {
    let prompt = lead_prompt();
    assert!(prompt.contains("--repo"), "{prompt}");
    assert!(prompt.contains("wzdr project repo list"), "{prompt}");
    assert!(prompt.contains("a change across two is two cards"), "{prompt}");
    let home = tempfile::tempdir().unwrap();
    sync(home.path(), "1").unwrap();
    let board = std::fs::read_to_string(home.path().join("skills/board/SKILL.md")).unwrap();
    assert!(
        board.contains(
            "Your card is one repository's: your worktree is in it, you see no other of the \
             project, and a sub-card you propose is on yours unless you name another."
        ),
        "{board}"
    );
    let skills = wzdr_engine::skills::listing(home.path()).unwrap();
    assert_eq!(wzdr_engine::skills::oversize(&skills), Vec::<String>::new());
}

#[test]
fn t02_no_embedded_text_names_a_harness() {
    let home = tempfile::tempdir().unwrap();
    sync(home.path(), "1").unwrap();
    let mut texts: Vec<(&str, String)> = vec![
        ("lead/PROMPT.md", lead_prompt().to_owned()),
        ("roles/worker.md", role_prompt("worker").unwrap().to_owned()),
        ("roles/researcher.md", role_prompt("researcher").unwrap().to_owned()),
        ("roles/qc.md", role_prompt("qc").unwrap().to_owned()),
    ];
    for skill in SKILLS {
        let body = std::fs::read_to_string(home.path().join("skills").join(skill)).unwrap();
        texts.push((skill, body));
    }

    let forbidden_words = ["claude", "hermes", "agy", "antigravity"];
    let forbidden_phrases = ["stop hook", "pre_llm_call", "wzdr lead hook", "claude.md"];
    for (name, text) in texts {
        let lower = text.to_ascii_lowercase();
        for phrase in forbidden_phrases {
            assert!(!lower.contains(phrase), "{name} mentions `{phrase}`");
        }
        for word in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
            assert!(!forbidden_words.contains(&word), "{name} names harness word `{word}`");
        }
    }
}

#[test]
fn t03_each_role_prompt_mentions_board_messages() {
    let sentence = "A message from the board may reach you in the middle of your work, between \
                    two of your steps: read it and act on it.";
    for role in ["worker", "researcher", "qc"] {
        let prompt = role_prompt(role).unwrap();
        assert!(prompt.contains(sentence), "{role}: {prompt}");
    }
}
