//! What the page reads of a run and of a card's work: the thread, the live line, the changes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, RunKind, Status};
use wzdr_core::snapshot::Launch;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_s_name_reaches_the_engine_whole() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let user = srv.user_token.clone();
    let new = NewCard {
        project: "demo".into(),
        title: "t".into(),
        description: String::new(),
        status: Some(Status::Todo),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    let card = srv.store.create_card(&Actor::Human, &new, FIXED_NOW).unwrap();
    let launch = Launch {
        card: card.id,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("claude-code".into()),
        entry_seq: card.entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    let run = srv.store.claim_run(&launch, FIXED_NOW + 1).unwrap().run.id;
    let get = |path: &str| srv.http("GET", path, Some(&user), None);

    let changes = get(&format!("/api/cards/{}/changes", card.id));
    assert_eq!((changes.status, &changes.json()["state"]), (200, &json!("branch")));
    // `<é &#?>` as an address holds it.
    let odd = "%3C%C3%A9%20%26%23%3F%3E";
    let lines = get(&format!("/api/cards/{}/changes/file?path={odd}&from=a%2Fb", card.id));
    assert_eq!(lines.json()["hunks"][0]["lines"], json!(["+<é &#?>|a/b"]));
    assert_eq!(get(&format!("/api/cards/{}/changes/file", card.id)).status, 400);
    assert_eq!(get("/api/cards/99/changes").status, 404);

    let told = get(&format!("/api/runs/{run}/transcript"));
    assert_eq!(told.json()["entries"], json!([{ "kind": "said", "text": "<b>hello</b>" }]));
    assert_eq!(get("/api/runs/99/transcript").status, 404);
    let doing = json!({
        "kind": "does", "action": "runs", "command": "cargo test", "about": null, "purpose": "tests",
    });
    let line = json!([{ "run": run, "card": card.id, "doing": doing, "since": FIXED_NOW + 1 }]);
    assert_eq!(get("/api/activity").json(), line);
}
