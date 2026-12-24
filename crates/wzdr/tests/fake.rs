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

fn ended_count(rig: &Rig, card: i64, count: usize) {
    wait("the runs to end", || {
        let runs = rig.get(&format!("/api/cards/{card}/runs"));
        let done = runs.as_array().unwrap().iter().filter(|run| !run["ended_at"].is_null()).count();
        (done >= count).then_some(())
    });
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
    let edit = log.find(r#""event":"edits""#).unwrap_or_else(|| panic!("{log}"));
    assert!(reminder < edit, "{log}");
}

#[test]
fn t12_a_refused_tool_ends_the_run_blocked() {
    let Some(rig) = rig() else { return };
    let id = card(&rig, "blocked Bash");
    let run = ended(&rig, id);
    assert_eq!(run["cause"], "blocked", "{run}");
    assert_eq!(run["note"], "permission refused: Bash — the script says so");
}

/// The user's side of a request: its form is in the board, its question answered.
fn card_in_backlog(rig: &Rig, script: &str) -> i64 {
    let description = format!("What to do.\n\nfake:\n{script}\n");
    let args = ["--json", "card", "create", "t", "-d", &description, "--assignee", "worker"];
    rig.run(&args).json()["id"].as_i64().unwrap()
}

#[test]
fn t20_the_form_the_gesture_and_the_mark_of_the_fake_agent() {
    let Some(rig) = rig() else { return };
    // `ask-form`: a request from a source, the card frozen on it.
    let source = r#"{"kind": "decision", "text": "Which?", "form": {"options": [{"id": "a", "label": "A", "recommended": true}, {"id": "b", "label": "B"}], "why": "cheaper"}}"#;
    let id = card(&rig, &format!("ask-form {source}"));
    ended(&rig, id);
    let request = &rig.get(&format!("/api/cards/{id}/requests"))[0];
    assert_eq!(
        (request["kind"].as_str(), request["asked_by"].as_str()),
        (Some("decision"), Some("worker-1"))
    );
    assert_eq!(request["form"]["options"][0]["id"], "a");
    assert!(!rig.card(id)["frozen"].is_null(), "frozen on its question");

    // `ask`: a frozen validation with an empty form.
    let id = card(&rig, "ask may I?");
    ended(&rig, id);
    let request = &rig.get(&format!("/api/cards/{id}/requests"))[0];
    assert_eq!(request["kind"], "validation");
    assert_eq!(
        request["form"],
        serde_json::json!({"context": "", "options": [], "why": "", "steps": [], "criteria": [], "fields": [], "links": []})
    );
    assert!(!rig.card(id)["frozen"].is_null());

    // `gesture`: a card of the user, the asker frozen on it.
    let id = card(&rig, "gesture Install the library");
    ended(&rig, id);
    let frozen = rig.card(id)["frozen"].clone();
    let gesture = frozen["until_cards"][0].as_i64().unwrap();
    let made = rig.card(gesture);
    assert_eq!((made["assignee"].as_str(), made["gesture_for"].as_i64()), (Some("user"), Some(id)));
    assert_eq!(made["title"], "Install the library");

    // `applied`: the answer of a request is marked by the agent of its card.
    let id = card_in_backlog(&rig, "applied 3\ncomment marked\nmove review");
    let ask = ["--json", "request", "ask", &id.to_string(), "ok?", "--kind", "validation"];
    let asked = rig.run_as(&rig.lead_token(), &ask).json()["id"].to_string();
    assert_eq!(asked, "3");
    rig.run(&["request", "answer", &asked, "--choice", "approved"]).ok();
    rig.run(&["card", "move", &id.to_string(), "todo"]).ok();
    ended(&rig, id);
    let marked = rig.get(&format!("/api/requests/{asked}"));
    assert_eq!(marked["applied_by"], "worker-1", "{marked}");
}

/// A rig whose workers are the one-shot fake agent, which takes its messages from a file and leaves
/// after each turn.
fn oneshot_rig() -> Option<Rig> {
    if !sandbox() {
        return None;
    }
    let rig = Rig::with_project();
    rig.run(&["role", "set", "worker", "--harness", "fake-oneshot"]).ok();
    Some(rig)
}

#[test]
fn t15_the_oneshot_agent_plays_a_turn_and_leaves_and_the_next_process_the_next() {
    let Some(rig) = oneshot_rig() else { return };
    let id = card(&rig, "comment first turn\nturn\ncomment second turn\nmove review");
    let run = ended(&rig, id);
    assert_eq!(run["cause"], "delivered", "{run}");
    let comments = rig.get(&format!("/api/cards/{id}/comments"));
    let bodies: Vec<&str> =
        comments.as_array().unwrap().iter().filter_map(|c| c["body"].as_str()).collect();
    assert_eq!(bodies, ["first turn", "second turn"], "{comments}");
    let log = rig.run(&["run", "log", &run["id"].to_string()]).ok();
    // Two processes, each said its session and found its input closed.
    assert_eq!(log.matches("\"event\":\"started\"").count(), 2, "{log}");
    assert_eq!(log.matches("input: 0 bytes").count(), 2, "{log}");
    assert_eq!(log.matches("\"event\":\"turn_ended\"").count(), 2, "{log}");
}

#[test]
fn t15_a_message_reaches_the_oneshot_agent_by_its_inbox() {
    let Some(rig) = oneshot_rig() else { return };
    let id = card(&rig, "sleep 1500\ncomment woke\nmove review");
    let run =
        wait("the run", || rig.get(&format!("/api/cards/{id}/runs"))[0]["id"].as_i64()).to_string();
    wait("the message to be taken", || {
        let sent = rig.run(&["--json", "run", "message", &run, "are you there?"]);
        // Told through a file: its line is queued, and the log below shows it was taken.
        (sent.json()["delivery"] == "queued").then_some(())
    });
    let ended = ended(&rig, id);
    assert_eq!(ended["cause"], "delivered", "{ended}");
    let log = rig.run(&["run", "log", &run]).ok();
    assert!(log.contains("message: [From the board, while you work]"), "{log}");
    assert!(log.contains("are you there?"), "{log}");
    let journal = rig.get("/api/events?after=0&limit=1000");
    // The first tries may come before the inbox is made: the one that was taken says so.
    let taken = journal
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "run.message" && e["data"]["delivery"] == "queued");
    assert!(taken, "{journal}");
}

#[test]
fn t40_a_script_cut_by_next_plays_the_part_of_each_launch() {
    let Some(rig) = rig() else { return };
    let answer_latest = |card_id: i64| {
        let requests = rig.get(&format!("/api/cards/{card_id}/requests"));
        let req_id = requests.as_array().unwrap().last().unwrap()["id"].as_i64().unwrap();
        rig.run(&["request", "answer", &req_id.to_string(), "--choice", "approved"]).ok();
    };
    let comment_bodies = |card_id: i64| -> Vec<String> {
        rig.get(&format!("/api/cards/{card_id}/comments"))
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["body"].as_str().map(str::to_owned))
            .collect()
    };

    let three_parts = card(
        &rig,
        "comment first\nask first?\nnext\ncomment second\nask second?\nnext\ncomment third\nask \
         third?",
    );
    ended_count(&rig, three_parts, 1);
    answer_latest(three_parts);
    ended_count(&rig, three_parts, 2);
    answer_latest(three_parts);
    ended_count(&rig, three_parts, 3);
    answer_latest(three_parts);
    ended_count(&rig, three_parts, 4);
    assert_eq!(comment_bodies(three_parts), ["first", "second", "third", "third"]);

    let whole = card(&rig, "comment whole\nask whole?");
    ended_count(&rig, whole, 1);
    answer_latest(whole);
    ended_count(&rig, whole, 2);
    assert_eq!(comment_bodies(whole), ["whole", "whole"]);
}

#[test]
fn c50_t05_fake_agent_prints_quota_line() {
    let Some(rig) = rig() else { return };
    let id = card(&rig, "quota five_hour 0.42 allowed");
    let ended = ended(&rig, id);
    let run = ended["id"].as_i64().unwrap().to_string();
    let log = rig.run(&["run", "log", &run]).ok();
    assert!(log.contains(r#""event":"quota""#), "{log}");
    assert!(log.contains(r#""name":"five_hour""#), "{log}");
    assert!(log.contains(r#""used":0.42"#), "{log}");
    assert!(log.contains(r#""status":"allowed""#), "{log}");
}

/// A file left behind comes back to the agent while it is still there to deal with it.
#[test]
fn a_handover_with_a_file_left_behind_is_refused_and_the_next_one_passes() {
    let Some(rig) = rig() else { return };
    let id = card(
        &rig,
        "commit a.txt the work\nruns mkdir __pycache__ && touch __pycache__/m.pyc\nmove review\n\
         comment refused\nruns rm -r __pycache__\nmove review",
    );
    let run = ended(&rig, id);
    assert_eq!(run["cause"], "delivered", "{run}");
    let log = rig.run(&["run", "log", &run["id"].to_string(), "--tail", "200"]).ok();
    assert!(log.contains("is not handed over"), "{log}");
    assert!(log.contains("?? __pycache__/"), "{log}");
    assert_eq!(rig.card(id)["status"], "review");
    // Refused once, handed over once.
    let events = rig.get("/api/events?limit=1000");
    let handed =
        events.as_array().unwrap().iter().filter(|e| {
            e["kind"] == "card.moved" && e["card_id"] == id && e["data"]["to"] == "review"
        });
    assert_eq!(handed.count(), 1);
}

/// The links of the worktree are the agent's to rewrite: the handover's question does not go through
/// them, so a rewritten one neither hides a file nor invents one.
#[test]
fn a_handover_looks_at_the_card_s_files_whatever_its_links_say() {
    let Some(rig) = rig() else { return };
    let id = card(
        &rig,
        "commit a.txt the work\n\
         runs admin=$(git rev-parse --git-dir) && git init -q $admin/planted && \
         echo $admin/planted/.git > $admin/commondir && rm .git && git init -q . && echo left > left.txt\n\
         move review\nruns rm left.txt\nmove review",
    );
    let run = ended(&rig, id);
    assert_eq!(run["cause"], "delivered", "{run}");
    let log = rig.run(&["run", "log", &run["id"].to_string(), "--tail", "200"]).ok();
    assert!(log.contains("?? left.txt"), "{log}");
    // Only the file: not the whole tree a repository made on the spot would call untracked.
    assert!(!log.contains("?? a.txt"), "{log}");
}
