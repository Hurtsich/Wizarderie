//! Test 8 (and run log/stop/dispatcher): `POST /api/runs/{id}/messages` writes comment and `run.message`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::{Value, json};
use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, RunKind, Status};
use wzdr_core::ports::Delivery;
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

    srv.engine.set_message_reply(Delivery::None);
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
                verify: None,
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t08b_a_message_says_what_became_of_it() {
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
    let run = srv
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
        .unwrap()
        .run
        .id;
    let path = format!("/api/runs/{run}/messages");
    let said = json!({"text": "go on"}).to_string();
    for (reply, delivery, delivered) in [
        (Delivery::Queued, "queued", false),
        (Delivery::Written, "written", true),
        (Delivery::None, "none", false),
    ] {
        srv.engine.set_message_reply(reply);
        let body = srv.http("POST", &path, Some(&u), Some(&said)).json();
        assert_eq!((&body["delivery"], &body["delivered"]), (&json!(delivery), &json!(delivered)));
    }
    // The journal says the same, the last three notes in order.
    let events = srv.http("GET", "/api/events?kind=run.message", Some(&u), None).json();
    let notes: Vec<(&Value, &Value)> = events
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|e| (&e["data"]["delivery"], &e["data"]["delivered"]))
        .collect();
    let (queued, written, none) = (json!("queued"), json!("written"), json!("none"));
    let (no, yes) = (json!(false), json!(true));
    assert_eq!(notes, [(&queued, &no), (&written, &yes), (&none, &no)]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_status_says_which_harnesses_the_board_counts_on() {
    let srv = support::TestServer::start().await;
    let expected = || {
        let reply = srv.http("GET", "/api/dispatcher", Some(&srv.user_token), None);
        reply.json()["harnesses"][0]["expected"].as_bool().unwrap()
    };
    // The fake engine's one harness is `claude-code`, the one the default roles name.
    assert!(expected());
    let hermes = wzdr_core::ports::HarnessInfo {
        id: "hermes".into(),
        available: false,
        version: None,
        detail: String::new(),
        reason: None,
        needs_network: true,
        suspension: None,
    };
    let known = std::slice::from_ref(&hermes);
    for mut role in srv.store.roles().unwrap() {
        role.harness.clone_from(&hermes.id);
        let user = wzdr_core::model::Actor::Human;
        srv.store.save_role(&user, &role, known, support::FIXED_NOW).unwrap();
    }
    assert!(!expected(), "no role names it and it never ran");
}
