//! The project routes over HTTP: who may archive, link and describe, and the path a project is
//! registered with (plan I3 §7, §7.2).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{FIXED_NOW, HttpReply, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, RunKind, Status};
use wzdr_core::snapshot::Launch;

fn register(srv: &TestServer, token: &str, slug: &str, repo: &str) -> HttpReply {
    let body = json!({"slug": slug, "name": slug, "repo": repo}).to_string();
    srv.http("POST", "/api/projects", Some(token), Some(&body))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t07_projects_over_http() {
    let srv = TestServer::start().await;
    let (u, l) = (srv.user_token.clone(), srv.lead_token.clone());
    create_project(&srv, "demo");
    create_project(&srv, "spare");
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

    // Who may archive, link, describe.
    for (who, token, status) in [("lead", &l, 403), ("agent", &agent, 403)] {
        let reply = srv.http("POST", "/api/projects/spare/archive", Some(token), None);
        assert_eq!(reply.status, status, "{who} archives: {}", reply.body);
    }
    let reply = srv.http("PUT", "/api/projects/demo/links/spare", Some(&agent), None);
    assert_eq!(reply.status, 403, "an agent links: {}", reply.body);
    let reply = srv.http("PUT", "/api/projects/demo/links/spare", Some(&l), None);
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.json()["builds_on"], json!(["spare"]));
    let other = srv.http("GET", "/api/projects/spare", Some(&u), None);
    assert_eq!(other.json()["used_by"], json!(["demo"]));

    let described = json!({"description": "An app"}).to_string();
    let reply = srv.http("PATCH", "/api/projects/demo", Some(&l), Some(&described));
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.json()["description"], "An app");
    // Only the user chooses how cards are merged.
    let by_pull_request = json!({"merge_mode": "pull_request"}).to_string();
    for (who, token) in [("lead", &l), ("agent", &agent)] {
        let reply = srv.http("PATCH", "/api/projects/demo", Some(token), Some(&by_pull_request));
        assert_eq!(reply.status, 403, "{who}: {}", reply.body);
    }
    let reply = srv.http("PATCH", "/api/projects/demo", Some(&u), Some(&by_pull_request));
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.json()["merge_mode"], "pull_request");
    let named = json!({"name": "Other"}).to_string();
    let reply = srv.http("PATCH", "/api/projects/demo", Some(&l), Some(&named));
    assert_eq!(reply.status, 403, "{}", reply.body);

    let reply = srv.http("POST", "/api/projects/spare/archive", Some(&u), None);
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(reply.json()["archived_at"].is_i64());

    // An unknown project is 404, for the user and for an agent.
    for (who, token) in [("user", &u), ("agent", &agent)] {
        let reply = srv.http("PATCH", "/api/projects/nope", Some(token), Some(&described));
        assert_eq!(reply.status, 404, "{who}: {}", reply.body);
    }
    let reply = srv.http("POST", "/api/projects/nope/archive", Some(&u), None);
    assert_eq!(reply.status, 404, "{}", reply.body);

    // A repository is one project's, whatever its spelling.
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("repo");
    std::fs::create_dir(&sub).unwrap();
    let real = std::fs::canonicalize(&sub).unwrap();
    let first = register(&srv, &u, "first", sub.to_str().unwrap());
    assert_eq!(first.status, 201, "{}", first.body);
    assert_eq!(first.json()["repo"], real.to_str().unwrap(), "the path the link resolves to");
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&sub, &link).unwrap();
    let spellings = [
        sub.to_str().unwrap().to_owned(),
        format!("{}/", sub.display()),
        format!("{}/../repo", sub.display()),
        link.to_str().unwrap().to_owned(),
    ];
    for (i, spelling) in spellings.iter().enumerate() {
        let again = register(&srv, &u, &format!("again{i}"), spelling);
        assert_eq!(again.status, 409, "{spelling}: {}", again.body);
        assert!(again.body.contains("`first`"), "{}", again.body);
    }

    // A path that names no folder, and one that is not absolute: 400 for the user, 403 for the others.
    for repo in ["/nowhere/at/all", "relative/path"] {
        let reply = register(&srv, &u, "bad", repo);
        assert_eq!(reply.status, 400, "{repo}: {}", reply.body);
        for (who, token) in [("lead", &l), ("agent", &agent)] {
            let reply = register(&srv, token, "bad", repo);
            assert_eq!(reply.status, 403, "{who} on {repo}: {}", reply.body);
        }
    }
}
