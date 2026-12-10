//! The deliverable routes (test 12 of C16; the delivery itself is the engine's, which is faked here).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, RunKind, Status};
use wzdr_core::ports::DeliverRequest;
use wzdr_core::snapshot::Launch;

/// A card of `demo` in `todo`, and the token of a run on it.
fn card_with_agent(srv: &TestServer) -> (i64, String) {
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
    (card.id, srv.store.claim_run(&launch, FIXED_NOW).unwrap().token)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t12_the_list_is_for_everybody_and_all_adds_the_replaced_files() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let (card, agent) = card_with_agent(&srv);
    let request = DeliverRequest {
        card,
        run: None,
        source: String::new(),
        domain: "docs".into(),
        element: "guide".into(),
        what: None,
        by: Actor::Human,
    };
    let (first, _) = srv.store.record_delivery(&request, "guide.md", FIXED_NOW).unwrap();
    let (second, _) = srv.store.record_delivery(&request, "guide.md", FIXED_NOW + 1).unwrap();

    let ids = |path: &str, token: &str| -> Vec<i64> {
        let reply = srv.http("GET", path, Some(token), None);
        assert_eq!(reply.status, 200, "{path}: {}", reply.body);
        let list = reply.json();
        list.as_array().unwrap().iter().map(|row| row["id"].as_i64().unwrap()).collect()
    };
    for token in [&srv.user_token, &srv.lead_token, &agent] {
        assert_eq!(ids("/api/deliverables?project=demo", token), [second.id]);
        assert_eq!(ids("/api/deliverables?project=demo&all=0", token), [second.id]);
        assert_eq!(ids("/api/deliverables?project=demo&all=1", token), [first.id, second.id]);
    }

    let user = Some(srv.user_token.as_str());
    let unknown = srv.http("GET", "/api/deliverables?project=nowhere", user, None);
    assert_eq!(unknown.status, 404, "{}", unknown.body);
    let unnamed = srv.http("GET", "/api/deliverables", user, None);
    assert_eq!(unnamed.status, 400, "{}", unnamed.body);
    assert_eq!(srv.http("GET", "/api/deliverables?project=demo", None, None).status, 401);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_element_is_a_domain_and_a_name() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let (card, _) = card_with_agent(&srv);
    let path = format!("/api/cards/{card}/deliveries");
    let post = |element: &str| {
        let body = json!({"file": "/a", "element": element}).to_string();
        srv.http("POST", &path, Some(&srv.user_token), Some(&body))
    };

    for element in ["guide", "a/b/c"] {
        let refused = post(element);
        assert_eq!(refused.status, 400, "{element}: {}", refused.body);
        assert!(refused.body.contains("<domain>/<element>"), "{}", refused.body);
    }
    // One `/`: the engine is asked, and the fake one has nothing to answer.
    assert_eq!(post("a/b").status, 500);
}
