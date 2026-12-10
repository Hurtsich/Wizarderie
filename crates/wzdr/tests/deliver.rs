//! `wzdr deliver` against the running server (tests 9 and 10 of C16, the whole stack).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::os::unix::fs::PermissionsExt;

use support::{Rig, sandbox, wait};
use wzdr_core::model::RunKind;
use wzdr_core::snapshot::Launch;
use wzdr_store::Store;

fn card(rig: &Rig, args: &[&str]) -> i64 {
    let all = [&["--json", "card", "create"][..], args].concat();
    rig.run(&all).json()["id"].as_i64().unwrap()
}

#[test]
fn a_file_is_delivered_from_where_the_command_stands_and_validated() {
    let rig = Rig::with_project();
    let id = card(&rig, &["one"]);
    let worktree = rig.repo.join(format!(".worktrees/card-{id}"));
    std::fs::create_dir_all(&worktree).unwrap();
    std::fs::write(worktree.join("guide.md"), "text").unwrap();
    let id = id.to_string();
    let deliver = |element: &str| {
        let args = ["deliver", &id, "guide.md", "--element", element, "--what", "the guide"];
        let mut command = rig.command(&args);
        command.current_dir(&worktree);
        support::Ran::from(command.output().unwrap())
    };

    let said = deliver("docs/guide").ok();
    assert_eq!(said, format!("delivered guide.md to deliverables/docs/guide/ for card #{id}\n"));
    let refused = deliver("a/b/c");
    assert_eq!((refused.code, refused.out.as_str()), (1, ""), "{}", refused.err);
    let listed = rig.get("/api/deliverables?project=repo");
    assert_eq!(listed[0]["what"], "the guide", "{listed}");

    // The dispatcher's loop rewrites the read-me when the card is validated.
    let readme = rig.home.join("projects/repo/deliverables/docs/guide/README.md");
    assert!(std::fs::read_to_string(&readme).unwrap().contains("validated: no"));
    rig.run(&["card", "move", &id, "done"]).ok();
    wait("the read-me of the validated card", || {
        std::fs::read_to_string(&readme).unwrap().contains("validated: yes (user, ").then_some(())
    });
}

/// The token of a run claimed by hand: no sandbox is needed to be refused.
#[test]
fn t9_an_agent_s_token_is_refused_for_another_card() {
    let rig = Rig::with_project();
    let mine = card(&rig, &["mine", "--assignee", "worker"]);
    let other = card(&rig, &["another's"]);
    // No harness is on this rig's `PATH`: the dispatcher claims nothing, the test does.
    rig.run(&["card", "move", &mine.to_string(), "todo"]).ok();
    let store = Store::open(&rig.home.join("wzdr.db"), &rig.home.join("backups"), 1).unwrap();
    let launch = Launch {
        card: mine,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("claude-code".into()),
        entry_seq: store.card(mine).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    let token = store.claim_run(&launch, 1).unwrap().token;
    let file = rig.repo.join(format!(".worktrees/card-{other}/a.txt"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "text").unwrap();

    let id = other.to_string();
    let args = ["deliver", &id, file.to_str().unwrap(), "--element", "docs/stolen"];
    let refused = rig.run_as(&token, &args);

    assert_eq!((refused.code, refused.out.as_str()), (1, ""), "{}", refused.err);
    assert!(refused.err.contains("on its own card only"), "{}", refused.err);
    assert!(!rig.home.join("projects/repo/deliverables/docs").exists(), "nothing written");
}

/// The run is the server's own, sandboxed by it; what the agent does in it is the hook of its commit.
#[test]
fn t10_from_its_sandbox_an_agent_delivers_and_writes_nothing_itself() {
    if !sandbox() {
        return;
    }
    let rig = Rig::with_project();
    rig.run(&["role", "set", "worker", "--harness", "fake"]).ok();
    let deliverables = rig.home.join("projects/repo/deliverables");
    let hook = rig.repo.join(".git/hooks/pre-commit");
    let script = format!(
        r#"#!/bin/sh
{{
  if (echo direct > '{folder}/direct.txt') 2>/dev/null; then echo wrote; else echo refused; fi
  wzdr deliver "$WZDR_CARD" hello.txt --element docs/hello; echo "own $?"
  work=$(echo "$WZDR_CONTEXT"/../../../projects/*/work/"$WZDR_CARD"-*)
  echo made > "$work/made.txt"
  wzdr deliver "$WZDR_CARD" "$work/made.txt" --element docs/made; echo "work $?"
}} > hook.log
"#,
        folder = deliverables.display()
    );
    std::fs::write(&hook, script).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

    let script = "fake:\ncommit hello.txt hello\nmove review";
    let id = card(&rig, &["deliver", "-d", script, "--assignee", "worker"]);
    rig.run(&["card", "move", &id.to_string(), "todo"]).ok();
    wait("the card in review", || (rig.card(id)["status"] == "review").then_some(()));

    let log = rig.repo.join(format!(".worktrees/card-{id}/hook.log"));
    let log = std::fs::read_to_string(log).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    let delivered = format!("delivered hello.txt to deliverables/docs/hello/ for card #{id}");
    assert_eq!(lines.first(), Some(&"refused"), "{log}");
    assert_eq!(lines.get(1..3), Some(&[delivered.as_str(), "own 0"][..]), "{log}");
    assert_eq!(lines.last(), Some(&"work 0"), "{log}");

    assert!(!deliverables.join("direct.txt").exists());
    let held = std::fs::read_to_string(deliverables.join("docs/hello/hello.txt")).unwrap();
    assert_eq!(held, "hello\n");
    let listed = rig.get("/api/deliverables?project=repo&all=1");
    assert_eq!(listed.as_array().unwrap().len(), 2, "{listed}");
    assert_eq!(listed[0]["delivered_by"], "worker-1", "{listed}");
    assert!(listed[0]["run_id"].is_i64(), "{listed}");
}
