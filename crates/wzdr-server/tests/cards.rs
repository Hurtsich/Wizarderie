//! Tests 5 and 7: card life over HTTP, and `GET /api/cards/{id}/why`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::dispatch::plan;
use wzdr_core::model::{Actor, EndCause, NewCard, RunKind, Status, Usage};
use wzdr_core::ports::EnginePort;
use wzdr_core::snapshot::Launch;
use wzdr_store::RunEnding;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t05_card_life_over_http() {
    let srv = TestServer::start().await;
    let u = srv.user_token.clone();
    let l = srv.lead_token.clone();
    let repo = tempfile::tempdir().unwrap();

    let proj = srv.http(
        "POST",
        "/api/projects",
        Some(&u),
        Some(&json!({"slug": "demo", "name": "Demo", "repo": repo.path()}).to_string()),
    );
    assert_eq!(proj.status, 201, "{}", proj.body);

    let created = srv.http(
        "POST",
        "/api/cards",
        Some(&u),
        Some(&json!({"project": "demo", "title": "Life", "description": "spec", "assignee": "worker", "reviewer": "qc"}).to_string()),
    );
    assert_eq!(created.status, 201, "{}", created.body);
    let card_id = created.json()["id"].as_i64().unwrap();
    assert_eq!(created.json()["status"], "backlog");

    let moved_todo =
        srv.http("POST", &format!("/api/cards/{card_id}/move"), Some(&u), Some(r#"{"to":"todo"}"#));
    assert_eq!(moved_todo.status, 200);
    assert_eq!(moved_todo.json()["status"], "todo");

    // Claim work run through the store.
    let card_now = srv.store.card(card_id).unwrap();
    let work = srv
        .store
        .claim_run(
            &Launch {
                card: card_id,
                kind: RunKind::Work,
                role: Some("worker".into()),
                instance: Some(1),
                harness: Some("claude-code".into()),
                entry_seq: card_now.entry_seq,
                resumed_from: None,
                session: None,
                sandboxed: true,
                trial: false,
            },
            FIXED_NOW + 1,
        )
        .unwrap();
    assert_eq!(work.card.status, Status::InProgress);

    // Agent moves card to `review`.
    let moved_rev = srv.http(
        "POST",
        &format!("/api/cards/{card_id}/move"),
        Some(&work.token),
        Some(r#"{"to":"review"}"#),
    );
    assert_eq!(moved_rev.status, 200, "{}", moved_rev.body);
    assert_eq!(moved_rev.json()["status"], "review");

    srv.store
        .end_run(
            work.run.id,
            &RunEnding {
                cause: EndCause::Delivered,
                note: None,
                verify: None,
                reset_at: None,
                head_sha: Some("sha-work".into()),
                usage: Usage::default(),
            },
            FIXED_NOW + 2,
        )
        .unwrap();

    // Claim review run (different harness than author to satisfy cross-harness if required,
    // and `prefer` is default; test `approved_sha` + delegation).
    let card_rev = srv.store.card(card_id).unwrap();
    let review = srv
        .store
        .claim_run(
            &Launch {
                card: card_id,
                kind: RunKind::Review,
                role: Some("qc".into()),
                instance: Some(1),
                harness: Some("claude-code".into()),
                entry_seq: card_rev.entry_seq,
                resumed_from: None,
                session: None,
                sandboxed: true,
                trial: false,
            },
            FIXED_NOW + 3,
        )
        .unwrap();
    srv.engine.set_reviewed_sha(review.run.id, "sha-work");
    srv.engine.set_branch_tip(card_id, "sha-work");

    // Agent review token approves.
    let approved = srv.http(
        "POST",
        &format!("/api/cards/{card_id}/review"),
        Some(&review.token),
        Some(r#"{"verdict":"approve"}"#),
    );
    assert_eq!(approved.status, 200, "{}", approved.body);
    assert_eq!(approved.json()["review_state"], "approved");
    assert_eq!(approved.json()["approved_sha"], "sha-work");

    srv.store
        .end_run(
            review.run.id,
            &RunEnding {
                cause: EndCause::Delivered,
                note: None,
                verify: None,
                reset_at: None,
                head_sha: None,
                usage: Usage::default(),
            },
            FIXED_NOW + 4,
        )
        .unwrap();

    // Lead validates by delegation.
    let validated =
        srv.http("POST", &format!("/api/cards/{card_id}/move"), Some(&l), Some(r#"{"to":"done"}"#));
    assert_eq!(validated.status, 200, "{}", validated.body);

    let detail = srv.http("GET", &format!("/api/cards/{card_id}"), Some(&u), None);
    assert_eq!(detail.status, 200, "{}", detail.body);
    let body = detail.json();
    assert_eq!(body["status"], "done");
    assert_eq!(body["delegated"], true);
    assert_eq!(body["validated_by"], "lead");
    assert_eq!(body["approved_sha"], "sha-work");
    assert_eq!(body["validated_sha"], "sha-work");
    assert!(body["running"].is_null());
    assert_eq!(body["comment_count"], 0);
    assert_eq!(body["sub_cards"], json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t07_why_returns_plan_reason_and_sentence() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");

    let card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "why card".into(),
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

    // Pause dispatching in settings so snapshot has a deterministic `Paused` reason.
    srv.store.set_setting(&Actor::Human, "dispatcher.paused", "on", FIXED_NOW + 1).unwrap();
    let mut snapshot = srv.engine.snapshot().unwrap();
    snapshot.settings.paused = true;
    let expected_why = plan(&snapshot).why.remove(&card.id).unwrap();
    srv.engine.set_snapshot(snapshot);

    let reply =
        srv.http("GET", &format!("/api/cards/{}/why", card.id), Some(&srv.user_token), None);
    assert_eq!(reply.status, 200, "{}", reply.body);
    let v = reply.json();
    assert_eq!(v["why"], serde_json::to_value(&expected_why).unwrap());
    assert_eq!(v["sentence"], expected_why.sentence());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t08_the_list_says_which_cards_wait_to_be_relaunched() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let u = srv.user_token.clone();

    let new = |title: &str| NewCard {
        project: "demo".into(),
        title: title.into(),
        description: String::new(),
        status: Some(Status::Todo),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    let stopped =
        srv.store.create_card(&Actor::Human, &new("its run was stopped"), FIXED_NOW).unwrap();
    let waiting = srv.store.create_card(&Actor::Human, &new("never ran"), FIXED_NOW).unwrap();

    // A work run claimed by hand, stopped on request: nothing starts on its own again.
    let at = srv.store.card(stopped.id).unwrap().entry_seq;
    let work = srv
        .store
        .claim_run(
            &Launch {
                card: stopped.id,
                kind: RunKind::Work,
                role: Some("worker".into()),
                instance: Some(1),
                harness: Some("claude-code".into()),
                entry_seq: at,
                resumed_from: None,
                session: None,
                sandboxed: true,
                trial: false,
            },
            FIXED_NOW + 1,
        )
        .unwrap();
    srv.store
        .end_run(
            work.run.id,
            &RunEnding {
                cause: EndCause::ByHuman,
                note: None,
                verify: None,
                reset_at: None,
                head_sha: None,
                usage: Usage::default(),
            },
            FIXED_NOW + 2,
        )
        .unwrap();

    let reply = srv.http("GET", "/api/cards", Some(&u), None);
    assert_eq!(reply.status, 200, "{}", reply.body);
    let mut seen: Vec<(i64, bool)> = reply
        .json()
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["id"].as_i64().unwrap(), c["stopped"].as_bool().unwrap()))
        .collect();
    seen.sort_unstable();
    assert_eq!(seen, vec![(stopped.id, true), (waiting.id, false)]);
}
