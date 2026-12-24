//! Test 6: review and validation SHAs come from `reviewed_sha` (agent) and `branch_tip` (user/lead).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, EndCause, NewCard, RunKind, Status, Usage};
use wzdr_core::snapshot::Launch;
use wzdr_store::RunEnding;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t06_review_and_validation_shas() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let u = srv.user_token.clone();

    // Card 1: agent reviews at `reviewed_sha` while `branch_tip` differs.
    let c1 = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "agent review".into(),
                description: String::new(),
                status: Some(Status::Review),
                priority: None,
                assignee: Some("worker".into()),
                reviewer: Some("qc".into()),
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW,
        )
        .unwrap();
    let rev_claim = srv
        .store
        .claim_run(
            &Launch {
                card: c1.id,
                kind: RunKind::Review,
                role: Some("qc".into()),
                instance: Some(1),
                harness: Some("claude-code".into()),
                entry_seq: c1.entry_seq,
                resumed_from: None,
                session: None,
                sandboxed: true,
                trial: false,
            },
            FIXED_NOW + 1,
        )
        .unwrap();

    srv.engine.set_reviewed_sha(rev_claim.run.id, "sha-reviewed-by-agent");
    srv.engine.set_branch_tip(c1.id, "sha-newer-branch-tip");

    let r1 = srv.http(
        "POST",
        &format!("/api/cards/{}/review", c1.id),
        Some(&rev_claim.token),
        Some(r#"{"verdict":"approve"}"#),
    );
    assert_eq!(r1.status, 200, "{}", r1.body);
    assert_eq!(r1.json()["approved_sha"], "sha-reviewed-by-agent");

    srv.store
        .end_run(
            rev_claim.run.id,
            &RunEnding {
                cause: EndCause::Delivered,
                note: None,
                verify: None,
                reset_at: None,
                head_sha: None,
                usage: Usage::default(),
            },
            FIXED_NOW + 2,
        )
        .unwrap();

    // Moving to `done` as user records `branch_tip` as `validated_sha`.
    let m1 =
        srv.http("POST", &format!("/api/cards/{}/move", c1.id), Some(&u), Some(r#"{"to":"done"}"#));
    assert_eq!(m1.status, 200, "{}", m1.body);
    assert_eq!(m1.json()["validated_sha"], "sha-newer-branch-tip");

    // Card 2: user approves → `approved_sha` equals `branch_tip(card)`.
    let c2 = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "user review".into(),
                description: String::new(),
                status: Some(Status::Review),
                priority: None,
                assignee: Some("worker".into()),
                reviewer: Some("qc".into()),
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW + 3,
        )
        .unwrap();
    srv.engine.set_branch_tip(c2.id, "sha-user-tip");

    let r2 = srv.http(
        "POST",
        &format!("/api/cards/{}/review", c2.id),
        Some(&u),
        Some(r#"{"verdict":"approve"}"#),
    );
    assert_eq!(r2.status, 200, "{}", r2.body);
    assert_eq!(r2.json()["approved_sha"], "sha-user-tip");
}
