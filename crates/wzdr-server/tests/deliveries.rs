//! The deliverable routes (test 12 of C16; the delivery itself is the engine's, which is faked here).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{FIXED_NOW, HttpReply, TestServer, create_project, sign_in};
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

const CSP: &str =
    "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:";

/// A board whose fake engine holds these files, each delivered once: their ids, in order.
fn delivered(srv: &TestServer, files: &[&str]) -> (String, Vec<i64>, tempfile::TempDir) {
    create_project(srv, "demo");
    let (card, agent) = card_with_agent(srv);
    let dir = tempfile::tempdir().unwrap();
    let ids = files
        .iter()
        .map(|file| {
            std::fs::write(dir.path().join(file), "<h1>hello</h1>").unwrap();
            let request = DeliverRequest {
                card,
                run: None,
                source: String::new(),
                domain: "docs".into(),
                element: "guide".into(),
                what: None,
                by: Actor::Human,
            };
            srv.store.record_delivery(&request, file, FIXED_NOW).unwrap().0.id
        })
        .collect();
    *srv.engine.deliverable_dir.lock().unwrap() = Some(dir.path().to_owned());
    (agent, ids, dir)
}

fn assert_protected(reply: &HttpReply, what: &str) {
    assert_eq!(reply.header("content-security-policy"), Some(CSP), "{what}");
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"), "{what}");
    assert_eq!(reply.header("referrer-policy"), Some("no-referrer"), "{what}");
    assert_eq!(reply.header("cache-control"), Some("no-store"), "{what}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_is_served_as_a_document_that_runs_nothing_and_the_rest_is_downloaded() {
    let srv = TestServer::start().await;
    let files = ["a.html", "b.md", "c.svg", "d.png", "e.pdf", "f \"é\".zip"];
    let (_, ids, _dir) = delivered(&srv, &files);
    let expected = [
        ("text/html; charset=utf-8", "inline; filename*=UTF-8''a.html"),
        ("text/plain; charset=utf-8", "inline; filename*=UTF-8''b.md"),
        ("application/octet-stream", "attachment; filename*=UTF-8''c.svg"),
        ("image/png", "inline; filename*=UTF-8''d.png"),
        ("application/pdf", "inline; filename*=UTF-8''e.pdf"),
        ("application/octet-stream", "attachment; filename*=UTF-8''f%20%22%C3%A9%22.zip"),
    ];
    for (id, (kind, disposition)) in ids.iter().zip(expected) {
        for token in [&srv.user_token, &srv.lead_token] {
            let path = format!("/api/deliverables/{id}/file");
            let reply = srv.http("GET", &path, Some(token), None);
            assert_eq!((reply.status, reply.body.as_str()), (200, "<h1>hello</h1>"), "{kind}");
            assert_eq!(reply.header("content-type"), Some(kind));
            assert_eq!(reply.header("content-disposition"), Some(disposition));
            assert_protected(&reply, kind);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_asks_for_a_credential_and_an_agent_s_is_not_one() {
    let srv = TestServer::start().await;
    let (agent, ids, _dir) = delivered(&srv, &["a.html"]);
    let file = format!("/api/deliverables/{}/file", ids[0]);
    let ticket = format!("/api/deliverables/{}/ticket", ids[0]);

    for (path, reply) in [
        ("none", srv.http("GET", &file, None, None)),
        ("made up", srv.http("GET", &format!("{file}?ticket=abc"), None, None)),
        ("unknown", srv.http("GET", "/api/deliverables/999/file", Some(&srv.user_token), None)),
        ("dots", srv.http("GET", "/api/deliverables/../file", Some(&srv.user_token), None)),
    ] {
        let expected = if matches!(path, "unknown" | "dots") { 404 } else { 401 };
        assert_eq!(reply.status, expected, "{path}: {}", reply.body);
        if path != "dots" {
            assert_protected(&reply, path);
        }
    }
    assert_eq!(srv.http("POST", &ticket, None, None).status, 401);
    let unknown = "/api/deliverables/999/ticket";
    assert_eq!(srv.http("POST", unknown, Some(&srv.user_token), None).status, 404);
    assert_eq!(srv.http("GET", &file, Some(&agent), None).status, 403);
    assert_eq!(srv.http("POST", &ticket, Some(&agent), None).status, 403);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_ticket_stands_for_a_session_in_a_tab_of_its_own_and_is_good_once() {
    let srv = TestServer::start().await;
    let (_, ids, _dir) = delivered(&srv, &["a.html", "b.html"]);
    let session = sign_in(&srv);
    let file = format!("/api/deliverables/{}/file", ids[0]);
    let ticket = || {
        let path = format!("/api/deliverables/{}/ticket", ids[0]);
        let reply = srv.http_headers("POST", &path, None, &session.headers(), None);
        assert_eq!(reply.status, 200, "{}", reply.body);
        reply.json()["url"].as_str().unwrap().to_owned()
    };

    // What the new tab sends by itself: the cookie, which alone opens nothing.
    let cookie = [("Cookie", session.cookie.as_str())];
    assert_eq!(srv.http_headers("GET", &file, None, &cookie, None).status, 401);

    let url = ticket();
    assert!(url.starts_with(&format!("{file}?ticket=")), "{url}");
    assert!(!url.contains(&srv.user_token), "no token in an address");
    assert_eq!(srv.http("HEAD", &url, None, None).status, 401, "a HEAD takes no ticket");
    let opened = srv.http("GET", &url, None, None);
    assert_eq!((opened.status, opened.body.as_str()), (200, "<h1>hello</h1>"));
    assert_protected(&opened, "by ticket");
    assert_eq!(srv.http("GET", &url, None, None).status, 401, "good once");

    let other = ticket().replace(&file, &format!("/api/deliverables/{}/file", ids[1]));
    assert_eq!(srv.http("GET", &other, None, None).status, 401, "another file");
    // A ticket opens a file, and nothing else.
    let elsewhere = ticket().replace(&file, "/api/cards");
    assert_eq!(srv.http("GET", &elsewhere, None, None).status, 401);
}
