//! The specification's routes over HTTP: who writes, who reads, what is refused (plan I3 §8).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, RunKind, Status};
use wzdr_core::snapshot::Launch;

fn agent_token(srv: &TestServer) -> String {
    let card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "work".into(),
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
    srv.store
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
        .token
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t08_the_specification_over_http() {
    let srv = TestServer::start().await;
    let (u, l) = (srv.user_token.clone(), srv.lead_token.clone());
    create_project(&srv, "demo");
    let agent = agent_token(&srv);
    let spec = "/api/projects/demo/spec";

    // Nothing yet: version 0, empty, for anyone with a token.
    let reply = srv.http("GET", spec, Some(&agent), None);
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(
        (reply.json()["version"].as_u64(), reply.json()["text"].as_str()),
        (Some(0), Some(""))
    );

    let body = |text: &str, base: u32| json!({"text": text, "base_version": base}).to_string();
    let saved = srv.http("PUT", spec, Some(&u), Some(&body("# One", 0)));
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(saved.json()["version"], 1);
    assert_eq!(saved.json()["author"], "user");
    let saved = srv.http("PUT", spec, Some(&l), Some(&body("# Two", 1)));
    assert_eq!(saved.status, 200, "{}", saved.body);
    assert_eq!(saved.json()["author"], "lead");

    let refused = srv.http("PUT", spec, Some(&agent), Some(&body("# Three", 2)));
    assert_eq!(refused.status, 403, "{}", refused.body);

    // A read as an agent.
    let current = srv.http("GET", spec, Some(&agent), None);
    assert_eq!(current.status, 200);
    assert_eq!(current.json()["text"], "# Two");
    let history = srv.http("GET", &format!("{spec}/versions"), Some(&agent), None);
    assert_eq!(history.status, 200, "{}", history.body);
    let versions: Vec<u64> =
        history.json().as_array().unwrap().iter().map(|v| v["version"].as_u64().unwrap()).collect();
    assert_eq!(versions, [2, 1]);
    assert!(!history.body.contains("# One"), "a history holds no text: {}", history.body);
    let first = srv.http("GET", &format!("{spec}/versions/1"), Some(&agent), None);
    assert_eq!(first.json()["text"], "# One");

    // A stale base, an unknown version, an unknown project.
    let stale = srv.http("PUT", spec, Some(&u), Some(&body("# Late", 1)));
    assert_eq!(stale.status, 409, "{}", stale.body);
    assert!(stale.body.contains("version 1") && stale.body.contains("version 2"), "{}", stale.body);
    let unknown = srv.http("GET", &format!("{spec}/versions/7"), Some(&u), None);
    assert_eq!(unknown.status, 404, "{}", unknown.body);
    for path in ["/api/projects/nope/spec", "/api/projects/nope/spec/versions"] {
        assert_eq!(srv.http("GET", path, Some(&u), None).status, 404, "{path}");
    }
    let missing = srv.http("PUT", "/api/projects/nope/spec", Some(&u), Some(&body("x", 0)));
    assert_eq!(missing.status, 404, "{}", missing.body);
    // Too long, and a note of two lines.
    let long = srv.http("PUT", spec, Some(&u), Some(&body(&"a".repeat(200_001), 2)));
    assert_eq!(long.status, 400);
    let note = json!({"text": "x", "base_version": 2, "note": "a\nb"}).to_string();
    assert_eq!(srv.http("PUT", spec, Some(&u), Some(&note)).status, 400);
}
