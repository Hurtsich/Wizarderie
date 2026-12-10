//! Test 8 (and run log/stop/dispatcher): `POST /api/runs/{id}/messages` writes comment and `run.message`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, RunKind, Status};
use wzdr_core::snapshot::Launch;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t08_message_run_writes_comment_when_undelivered() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let u = srv.user_token.clone();

    let card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "running".into(),
                description: String::new(),
                status: Some(Status::Todo),
                priority: None,
                assignee: Some("worker".into()),
                reviewer: None,
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW,
        )
        .unwrap();
    let claimed = srv
        .store
        .claim_run(
            &Launch {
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
            },
            FIXED_NOW + 1,
        )
        .unwrap();

    srv.engine.set_message_reply(false);
    srv.engine.set_run_log(claimed.run.id, vec!["line 1".into(), "line 2".into()]);

    let msg = srv.http(
        "POST",
        &format!("/api/runs/{}/messages", claimed.run.id),
        Some(&u),
        Some(&json!({"text": "steer instruction"}).to_string()),
    );
    assert_eq!(msg.status, 200, "{}", msg.body);
    let body = msg.json();
    assert_eq!(body["delivered"], false);
    assert_eq!(body["comment"]["body"], "steer instruction");
    let comment_id = body["comment"]["id"].as_i64().unwrap();

    // Comment is present on the card.
    let comments =
        srv.http("GET", &format!("/api/cards/{}/comments", card.id), Some(&u), None).json();
    assert_eq!(comments.as_array().unwrap().len(), 1);
    assert_eq!(comments[0]["id"], comment_id);
    assert_eq!(comments[0]["body"], "steer instruction");

    // Journal holds `run.message` with `delivered: false` and `comment_id`.
    let events = srv.http("GET", "/api/events?after=0", Some(&u), None).json();
    let note = events
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "run.message")
        .expect("run.message event");
    assert_eq!(note["data"]["delivered"], false);
    assert_eq!(note["data"]["comment_id"], comment_id);
    assert_eq!(note["data"]["run"], claimed.run.id);

    // Log tail & stop reach the fake engine.
    let log = srv.http("GET", &format!("/api/runs/{}/log?tail=1", claimed.run.id), Some(&u), None);
    assert_eq!(log.status, 200);
    assert_eq!(log.json(), json!(["line 2"]));

    let stop = srv.http("POST", &format!("/api/runs/{}/stop", claimed.run.id), Some(&u), None);
    assert_eq!(stop.status, 200);
    assert_eq!(srv.engine.stop_calls(), vec![claimed.run.id]);

    // Ended run still accepts a message as a card comment + `delivered: false` (§10.3 fallback).
    srv.store
        .end_run(
            claimed.run.id,
            &wzdr_store::RunEnding {
                cause: wzdr_core::model::EndCause::ByHuman,
                note: None,
                reset_at: None,
                head_sha: None,
                usage: wzdr_core::model::Usage::default(),
            },
            FIXED_NOW + 2,
        )
        .unwrap();
    let after_end = srv.http(
        "POST",
        &format!("/api/runs/{}/messages", claimed.run.id),
        Some(&u),
        Some(&json!({"text": "post-end note"}).to_string()),
    );
    assert_eq!(after_end.status, 200, "{}", after_end.body);
    assert_eq!(after_end.json()["delivered"], false);
    assert_eq!(after_end.json()["comment"]["body"], "post-end note");
}
