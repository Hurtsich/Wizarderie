//! `GET /api/setup`: the state of the installation, judged on the actor before any probe runs
//! (plan I3 §12.1).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, RunKind, Status};
use wzdr_core::setup::STEPS;
use wzdr_core::snapshot::Launch;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t09_the_state_is_the_users_and_the_leads_and_an_agent_starts_no_probe() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    for (who, token) in [("user", srv.user_token.clone()), ("lead", srv.lead_token.clone())] {
        let reply = srv.http("GET", "/api/setup", Some(&token), None);
        assert_eq!(reply.status, 200, "{who}: {}", reply.body);
        let ids: Vec<String> = reply.json()["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|step| step["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids, STEPS, "{who}");
        assert_eq!(reply.json()["complete"], true, "{who}: {}", reply.body);
    }
    assert_eq!(srv.engine.setup_calls(), 2);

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
    let agent = srv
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
        .token;
    let reply = srv.http("GET", "/api/setup", Some(&agent), None);
    assert_eq!(reply.status, 403, "{}", reply.body);
    assert_eq!(srv.engine.setup_calls(), 2, "the actor is judged before a probe runs");
    assert_eq!(srv.http("GET", "/api/setup", None, None).status, 401);
}
