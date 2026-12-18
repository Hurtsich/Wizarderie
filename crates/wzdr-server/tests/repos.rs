//! A project's repositories more over HTTP: who adds one, and what is read before what (plan I3
//! §7.3, §13.1).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{FIXED_NOW, HttpReply, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, RunKind, Status};
use wzdr_core::snapshot::Launch;

fn add(srv: &TestServer, token: &str, slug: &str, body: serde_json::Value) -> HttpReply {
    srv.http("POST", &format!("/api/projects/{slug}/repos"), Some(token), Some(&body.to_string()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t08_repositories_over_http() {
    let srv = TestServer::start().await;
    let (u, l) = (srv.user_token.clone(), srv.lead_token.clone());
    create_project(&srv, "demo");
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
    let dir = tempfile::tempdir().unwrap();
    let web = dir.path().join("Web");
    std::fs::create_dir(&web).unwrap();
    let real = std::fs::canonicalize(&web).unwrap();

    // Who adds: the user alone.
    for (who, token) in [("lead", &l), ("agent", &agent)] {
        let reply = add(&srv, token, "demo", json!({"path": web}));
        assert_eq!(reply.status, 403, "{who}: {}", reply.body);
    }
    let reply = add(&srv, &u, "demo", json!({"path": web}));
    assert_eq!(reply.status, 201, "{}", reply.body);
    assert_eq!(reply.json()["name"], "web");
    assert_eq!(reply.json()["main_branch"], "main");

    // Added through a link, it holds the path the link resolves to.
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&web, &link).unwrap();
    let api = dir.path().join("api");
    std::fs::create_dir(&api).unwrap();
    let again = add(&srv, &u, "demo", json!({"path": link, "name": "again"}));
    assert_eq!(again.status, 409, "the same folder through a link: {}", again.body);
    let reply = add(&srv, &u, "demo", json!({"path": api, "verify_cmd": "make t"}));
    assert_eq!(reply.status, 201, "{}", reply.body);

    let listed = srv.http("GET", "/api/projects/demo/repos", Some(&agent), None);
    assert_eq!(listed.status, 200, "{}", listed.body);
    let names: Vec<String> = listed
        .json()
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["api", "web"]);
    assert_eq!(listed.json()[1]["path"], real.to_str().unwrap());

    // The actor is judged before the path is read: a path that names no folder is 400 for the user
    // and 403 for the others, on a project that exists and on a slug no project has.
    for slug in ["demo", "nobody"] {
        for path in ["/nowhere/at/all", "relative/path"] {
            let reply = add(&srv, &u, slug, json!({"path": path}));
            let expected = 400;
            assert_eq!(reply.status, expected, "user, {slug}, {path}: {}", reply.body);
            for (who, token) in [("lead", &l), ("agent", &agent)] {
                let reply = add(&srv, token, slug, json!({"path": path}));
                assert_eq!(reply.status, 403, "{who}, {slug}, {path}: {}", reply.body);
            }
        }
    }
    // For the user, a folder that exists on a slug no project has is 404.
    let reply = add(&srv, &u, "nobody", json!({"path": dir.path()}));
    assert_eq!(reply.status, 404, "{}", reply.body);
    // A name that is not allowed.
    let reply = add(&srv, &u, "demo", json!({"path": dir.path(), "name": "Bad Name"}));
    assert_eq!(reply.status, 400, "{}", reply.body);

    // A patch, then a card made on the repository, then a removal refused and a removal allowed.
    let patch = json!({"main_branch": "trunk", "verify_cmd": "npm t"}).to_string();
    let patched = srv.http("PATCH", "/api/projects/demo/repos/web", Some(&u), Some(&patch));
    assert_eq!(patched.status, 200, "{}", patched.body);
    assert_eq!(patched.json()["main_branch"], "trunk");
    for (who, token) in [("lead", &l), ("agent", &agent)] {
        let reply = srv.http("PATCH", "/api/projects/demo/repos/web", Some(token), Some(&patch));
        assert_eq!(reply.status, 403, "{who}: {}", reply.body);
    }
    let missing = srv.http("PATCH", "/api/projects/demo/repos/nope", Some(&u), Some(&patch));
    assert_eq!(missing.status, 404, "{}", missing.body);

    let made = json!({"project": "demo", "title": "On web", "repo": "web"}).to_string();
    let made = srv.http("POST", "/api/cards", Some(&u), Some(&made));
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.json()["repo"], "web");
    let id = made.json()["id"].as_i64().unwrap();
    let unknown = json!({"project": "demo", "title": "Nowhere", "repo": "nope"}).to_string();
    let unknown = srv.http("POST", "/api/cards", Some(&u), Some(&unknown));
    assert_eq!(unknown.status, 400, "{}", unknown.body);
    assert!(unknown.body.contains("api, web"), "{}", unknown.body);

    let back = srv.http(
        "PATCH",
        &format!("/api/cards/{id}"),
        Some(&u),
        Some(&json!({"repo": "api"}).to_string()),
    );
    assert_eq!(back.status, 200, "{}", back.body);
    assert_eq!(back.json()["repo"], "api");
    let own = srv.http(
        "PATCH",
        &format!("/api/cards/{id}"),
        Some(&u),
        Some(&json!({"repo": ""}).to_string()),
    );
    assert_eq!(own.status, 200, "{}", own.body);
    assert!(own.json()["repo"].is_null());
    let again = srv.http(
        "PATCH",
        &format!("/api/cards/{id}"),
        Some(&u),
        Some(&json!({"repo": "web"}).to_string()),
    );
    assert_eq!(again.status, 200, "{}", again.body);
    let refused = srv.http("DELETE", "/api/projects/demo/repos/web", Some(&u), None);
    assert_eq!(refused.status, 409, "{}", refused.body);
    let removed = srv.http("DELETE", "/api/projects/demo/repos/api", Some(&u), None);
    assert_eq!(removed.status, 200, "{}", removed.body);
    assert_eq!(removed.json().as_array().unwrap().len(), 1);
    let gone = srv.http("DELETE", "/api/projects/demo/repos/api", Some(&u), None);
    assert_eq!(gone.status, 404, "{}", gone.body);
}
