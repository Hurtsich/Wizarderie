//! Tests 10 and 11: lead inbox, ack cursor, long-poll wait, watch armed/present, and spec.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::time::Duration;

use serde_json::json;
use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, RunKind, Status};
use wzdr_server::now;

fn agent_propose(srv: &TestServer, title: &str) {
    let agent = Actor::Agent {
        role: "worker".into(),
        instance: 1,
        run: 1,
        card: 1,
        kind: RunKind::Work,
        harness: "claude-code".into(),
    };
    srv.store
        .create_card(
            &agent,
            &NewCard {
                project: "demo".into(),
                title: title.into(),
                description: String::new(),
                status: Some(Status::Backlog),
                priority: None,
                assignee: None,
                reviewer: None,
                parent_id: None,
                proposal: true,
            },
            FIXED_NOW + 10,
        )
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t10_lead_inbox_and_ack() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let l = srv.lead_token.clone();

    assert_eq!(srv.http("GET", "/api/lead/inbox", Some(&l), None).json()["notices"], json!([]));

    agent_propose(&srv, "proposed task");

    let inbox = srv.http("GET", "/api/lead/inbox", Some(&l), None);
    assert_eq!(inbox.status, 200);
    let v = inbox.json();
    assert_eq!(v["notices"].as_array().unwrap().len(), 1);
    assert_eq!(v["notices"][0]["kind"], "proposal");
    let cursor = v["cursor"].as_i64().unwrap();
    assert!(cursor > 0);

    // Ack empties inbox.
    let ack = srv.http(
        "POST",
        "/api/lead/inbox/ack",
        Some(&l),
        Some(&json!({"cursor": cursor}).to_string()),
    );
    assert_eq!(ack.status, 200);
    assert_eq!(ack.json()["cursor"], cursor);

    let after_ack = srv.http("GET", "/api/lead/inbox", Some(&l), None).json();
    assert_eq!(after_ack["notices"], json!([]));

    // Ack with an older cursor changes nothing.
    let older = srv.http(
        "POST",
        "/api/lead/inbox/ack",
        Some(&l),
        Some(&json!({"cursor": cursor - 1}).to_string()),
    );
    assert_eq!(older.status, 200);
    assert_eq!(older.json()["cursor"], cursor);
    assert_eq!(srv.http("GET", "/api/lead/inbox", Some(&l), None).json()["notices"], json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t11_lead_wait_immediate_hold_wakeup_and_timeout() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let l = srv.lead_token.clone();

    // `session` records session and marks lead present.
    assert!(!srv.watch.present(now()));
    let sess = srv.http(
        "POST",
        "/api/lead/session",
        Some(&l),
        Some(r#"{"harness":"claude-code","session":"s-1"}"#),
    );
    assert_eq!(sess.status, 200);
    assert!(srv.watch.present(now()));

    // `spec` returns LeadLaunch.
    let spec = srv.http("GET", "/api/lead/spec", Some(&l), None);
    assert_eq!(spec.status, 200);
    assert_eq!(spec.json()["program"], "claude");

    // 1. Returns at once when a notice already exists.
    agent_propose(&srv, "ready notice");
    let immediate = srv.http("GET", "/api/lead/wait?timeout=10", Some(&l), None);
    assert_eq!(immediate.status, 200);
    let cursor = immediate.json()["cursor"].as_i64().unwrap();
    srv.http("POST", "/api/lead/inbox/ack", Some(&l), Some(&json!({"cursor": cursor}).to_string()));

    // 2. Otherwise holds, `armed` is true meanwhile, and a notice written during wait ends it.
    assert!(!srv.watch.armed());
    let wait_url = srv.url("/api/lead/wait?timeout=10");
    let lead_tok = l.clone();
    let waiter = tokio::task::spawn_blocking(move || {
        let agent = ureq::config::Config::builder().http_status_as_error(false).build().new_agent();
        let resp = agent
            .get(&wait_url)
            .header("Authorization", &format!("Bearer {lead_tok}"))
            .call()
            .unwrap();
        let status = resp.status().as_u16();
        let body = resp.into_body().read_to_string().unwrap();
        (status, body)
    });

    // Wait until the handler marks the watch armed.
    for _ in 0..40 {
        if srv.watch.armed() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(srv.watch.armed(), "watch must be armed while wait holds");

    // Trigger a new notice while wait is holding.
    agent_propose(&srv, "wakes wait");
    let (status, body) = waiter.await.unwrap();
    assert_eq!(status, 200, "{body}");
    let body_json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body_json["notices"].as_array().unwrap().len(), 1);
    for _ in 0..20 {
        if !srv.watch.armed() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!srv.watch.armed(), "watch must be disarmed after wait returns");

    let c2 = body_json["cursor"].as_i64().unwrap();
    srv.http("POST", "/api/lead/inbox/ack", Some(&l), Some(&json!({"cursor": c2}).to_string()));

    // 3. Timeout returns 204 and refreshes last_seen so lead remains present.
    let timed_out = srv.http("GET", "/api/lead/wait?timeout=1", Some(&l), None);
    assert_eq!(timed_out.status, 204);
    assert!(!srv.watch.armed());
    assert!(srv.watch.present(now()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t11b_serve_shutdown_closes_held_wait() {
    let mut srv = TestServer::start().await;
    create_project(&srv, "demo");
    let wait_url = srv.url("/api/lead/wait?timeout=3600");
    let lead_tok = srv.lead_token.clone();

    let waiter = tokio::task::spawn_blocking(move || {
        let agent = ureq::config::Config::builder().http_status_as_error(false).build().new_agent();
        agent.get(&wait_url).header("Authorization", &format!("Bearer {lead_tok}")).call()
    });

    for _ in 0..40 {
        if srv.watch.armed() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(srv.watch.armed(), "watch must be armed while wait holds");

    let stopped = tokio::time::timeout(Duration::from_secs(3), srv.shutdown()).await;
    assert!(matches!(stopped, Ok(Ok(()))), "serve did not return on shutdown: {stopped:?}");
    assert!(!srv.watch.armed(), "watch must disarm when shutdown closes wait");
    let wait_res = tokio::time::timeout(Duration::from_secs(2), waiter).await;
    assert!(wait_res.is_ok(), "wait client did not unblock on shutdown");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t14_the_inbox_carries_the_answers_still_to_apply() {
    use wzdr_core::model::{NewRequest, RequestAnswer, RequestForm, RequestKind};
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let l = srv.lead_token.clone();
    let card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "asker".into(),
                description: String::new(),
                status: Some(Status::InProgress),
                priority: None,
                assignee: Some("worker".into()),
                reviewer: None,
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW,
        )
        .unwrap()
        .id;
    let ask = NewRequest {
        kind: RequestKind::Trial,
        text: "try it".into(),
        form: RequestForm { steps: vec!["press it".into()], ..Default::default() },
        freeze: false,
    };
    let request = srv.store.ask(&Actor::Lead, card, &ask, FIXED_NOW + 1).unwrap();
    // Asked, not answered: nothing to apply.
    let inbox = srv.http("GET", "/api/lead/inbox", Some(&l), None).json();
    assert_eq!(inbox["unapplied"], json!([]));

    let answer =
        RequestAnswer { choice: Some("passed".into()), values: Default::default(), text: None };
    srv.store.answer(&Actor::Human, request.id, &answer, FIXED_NOW + 2).unwrap();
    let inbox = srv.http("GET", "/api/lead/inbox", Some(&l), None).json();
    assert_eq!(inbox["unapplied"][0]["id"], request.id);
    assert_eq!(inbox["notices"][0]["kind"], "request_answered");

    // Acknowledging the inbox does not remove it, and an empty inbox still carries it.
    let cursor = inbox["cursor"].as_i64().unwrap();
    srv.http("POST", "/api/lead/inbox/ack", Some(&l), Some(&json!({"cursor": cursor}).to_string()));
    let inbox = srv.http("GET", "/api/lead/inbox", Some(&l), None).json();
    assert_eq!(inbox["notices"], json!([]));
    assert_eq!(inbox["unapplied"][0]["id"], request.id);

    // Applying it does.
    let applied = srv.http(
        "POST",
        &format!("/api/requests/{}/applied", request.id),
        Some(&l),
        Some(r#"{"note":"done"}"#),
    );
    assert_eq!(applied.status, 200, "{}", applied.body);
    let inbox = srv.http("GET", "/api/lead/inbox", Some(&l), None).json();
    assert_eq!(inbox["unapplied"], json!([]));
}
