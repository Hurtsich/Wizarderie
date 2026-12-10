#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The installation of the skills, and what a start of the engine does with it.

mod support;

use sha2::{Digest, Sha256};
use support::Rig;
use wzdr_engine::{lead_prompt, role_prompt, sync};

const SKILLS: [&str; 4] =
    ["board/SKILL.md", "git-in-a-card/SKILL.md", "handing-over/SKILL.md", "reviewing/SKILL.md"];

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
