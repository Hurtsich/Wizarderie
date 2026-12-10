//! `wzdr deliver` against the running server (tests 9 and 10 of C16).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::os::unix::fs::PermissionsExt;

use support::{Rig, sandbox, wait};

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

/// The run is the server's own, sandboxed by it; what the agent does in it is the hook of its commit.
#[test]
fn t9_t10_from_its_sandbox_an_agent_delivers_for_its_card_and_writes_nothing_itself() {
    if !sandbox() {
        return;
    }
    let rig = Rig::with_project();
    rig.run(&["role", "set", "worker", "--harness", "fake"]).ok();
    let other = card(&rig, &["another's"]);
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
  wzdr deliver {other} hello.txt --element docs/stolen 2>&1; echo "other $?"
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
    assert_eq!(lines.last(), Some(&"other 1"), "{log}");
    assert!(log.contains("work 0"), "{log}");
    assert!(log.contains("on its own card only"), "{log}");

    assert!(!deliverables.join("direct.txt").exists());
    assert!(!deliverables.join("docs/stolen").exists(), "nothing written");
    let held = std::fs::read_to_string(deliverables.join("docs/hello/hello.txt")).unwrap();
    assert_eq!(held, "hello\n");
    let listed = rig.get("/api/deliverables?project=repo&all=1");
    assert_eq!(listed.as_array().unwrap().len(), 2, "{listed}");
    assert_eq!(listed[0]["delivered_by"], "worker-1", "{listed}");
    assert!(listed[0]["run_id"].is_i64(), "{listed}");
}
