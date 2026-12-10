//! The fake agent in a real run (test 12).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::Value;
use support::{Rig, git, sandbox, wait};

/// A rig whose workers are the fake agent, sandboxed as the seeded role says; `None` without a
/// sandbox here.
fn rig() -> Option<Rig> {
    if !sandbox() {
        return None;
    }
    let rig = Rig::with_project();
    rig.run(&["role", "set", "worker", "--harness", "fake"]).ok();
    Some(rig)
}

fn card(rig: &Rig, script: &str) -> i64 {
    let description = format!("What to do.\n\nfake:\n{script}\n");
    let args = [
        "--json",
        "card",
        "create",
        "t",
        "-d",
        &description,
        "--assignee",
        "worker",
        "--reviewer",
        "user",
        "--status",
        "todo",
    ];
    rig.run(&args).json()["id"].as_i64().unwrap()
}

fn ended(rig: &Rig, card: i64) -> Value {
    wait("the end of the run", || {
        let runs = rig.get(&format!("/api/cards/{card}/runs"));
        runs.as_array().unwrap().iter().find(|run| !run["ended_at"].is_null()).cloned()
    })
}

#[test]
fn t12_the_fake_agent_commits_comments_and_hands_over() {
    let Some(rig) = rig() else { return };
    let id =
        card(&rig, "commit notes/hello.txt hello from the fake\ncomment it is done\nmove review");
    let run = ended(&rig, id);
    assert_eq!(run["cause"], "delivered", "{run}");
    assert_eq!(run["sandboxed"], true);

    assert_eq!(rig.card(id)["status"], "review");
    let branch = format!("card/{id}");
    // The commit is in the card's private store, which the repository reads while the card lives.
    let subject = git(&rig.repo, &["log", "-1", "--format=%s|%an", &branch]);
    assert_eq!(subject, "hello from the fake|wzdr-worker");
    assert_eq!(
        git(&rig.repo, &["show", &format!("{branch}:notes/hello.txt")]),
        "hello from the fake"
    );
    let comments = rig.get(&format!("/api/cards/{id}/comments"));
    assert_eq!(comments[0]["author"], "worker-1");
    assert_eq!(comments[0]["body"], "it is done");
}

#[test]
fn t12_a_message_and_a_reminder_each_reach_the_fake_agent() {
    let Some(rig) = rig() else { return };
    // A turn that ends with nothing delivered is reminded once, then given up.
    let id = card(&rig, "sleep 1500\nturn");
    let run = wait("the run", || {
        let runs = rig.get(&format!("/api/cards/{id}/runs"));
        runs[0]["id"].as_i64()
    })
    .to_string();
    wait("the message to be taken", || {
        let sent = rig.run(&["--json", "run", "message", &run, "are you there?"]);
        (sent.json()["delivered"] == true).then_some(())
    });
    let ended = ended(&rig, id);
    assert_eq!(ended["cause"], "no_delivery", "{ended}");
    let log = rig.run(&["run", "log", &run]).ok();
    assert!(log.contains("message: are you there?"), "{log}");
}

#[test]
fn t12_the_script_goes_on_at_the_reminder() {
    let Some(rig) = rig() else { return };
    let id = card(&rig, "turn\ncommit a.txt after the reminder\nmove review");
    let run = ended(&rig, id);
    assert_eq!(run["cause"], "delivered", "{run}");
    let log = rig.run(&["run", "log", &run["id"].to_string()]).ok();
    // Told once, and the work done after it.
    let reminder = log.find("message: ").unwrap_or_else(|| panic!("{log}"));
    assert!(reminder < log.find("Commit").unwrap(), "{log}");
}

#[test]
fn t12_a_refused_tool_ends_the_run_blocked() {
    let Some(rig) = rig() else { return };
    let id = card(&rig, "blocked Bash");
    let run = ended(&rig, id);
    assert_eq!(run["cause"], "blocked", "{run}");
    assert_eq!(run["note"], "permission refused: Bash — the script says so");
}
