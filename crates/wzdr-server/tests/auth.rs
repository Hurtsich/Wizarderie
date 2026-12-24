//! Tests 1 to 4, 12, and 13: auth, origin/host, loopback bind, who-table, errors, and UI fallback.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;

use serde_json::json;
use support::{FIXED_NOW, TestServer, create_project, page_session, sign_in};
use wzdr_core::model::{
    Actor, CardId, EndCause, NewCard, NewSpec, RequestKind, RunKind, Status, Usage,
};
use wzdr_core::snapshot::Launch;
use wzdr_server::{ROUTES, bind};

fn sample_path(template: &str) -> String {
    template
        .replace("{slug}", "demo")
        .replace("{name}", "worker")
        .replace("{key}", "dispatcher.paused")
        .replace("{id}", "1")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t01_missing_or_revoked_token_is_401() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");

    for &(method, path) in ROUTES {
        let concrete = sample_path(path);
        let reply = srv.http(method, &concrete, None, None);
        if path == "/api/health" && method == "GET" {
            assert_eq!(reply.status, 200, "GET /api/health without token");
        } else if path == "/api/session" && method == "POST" {
            // The exchange of a one-time code needs no token; the code is its proof.
            let guess = srv.http(method, &concrete, None, Some(r#"{"code":"ABCDE12345"}"#));
            assert_eq!(guess.status, 401, "a made-up code: {}", guess.body);
        } else {
            assert_eq!(reply.status, 401, "{method} {concrete} without token: {}", reply.body);
            let err = reply.json();
            assert_eq!(err["error"]["status"], 401);
            assert_eq!(err["error"]["code"], "unauthorized");
        }
    }

    let bad = srv.http("GET", "/api/whoami", Some("not-a-valid-token"), None);
    assert_eq!(bad.status, 401);

    // Revoked run token returns 401 after run ends.
    let card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "card".into(),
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
    assert_eq!(srv.http("GET", "/api/whoami", Some(&claimed.token), None).status, 200);

    srv.store
        .end_run(
            claimed.run.id,
            &wzdr_store::RunEnding {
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
    let revoked = srv.http("GET", "/api/whoami", Some(&claimed.token), None);
    assert_eq!(revoked.status, 401, "revoked run token must be 401: {}", revoked.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t02_origin_and_host_guard() {
    let srv = TestServer::start().await;
    let tok = Some(srv.user_token.as_str());

    // Evil Origin refused even with a valid token.
    let bad_origin =
        srv.http_headers("GET", "/api/whoami", tok, &[("Origin", "http://evil.example")], None);
    assert_eq!(bad_origin.status, 403, "{}", bad_origin.body);

    // Health and UI also refuse evil Origin.
    assert_eq!(
        srv.http_headers("GET", "/api/health", None, &[("Origin", "http://evil.example")], None)
            .status,
        403
    );
    assert_eq!(
        srv.http_headers("GET", "/", None, &[("Origin", "http://evil.example")], None).status,
        403
    );

    // Allowed origins pass.
    let own_ip = format!("http://127.0.0.1:{}", srv.port);
    let own_local = format!("http://localhost:{}", srv.port);
    for origin in
        [own_ip.as_str(), own_local.as_str(), "tauri://localhost", "http://tauri.localhost"]
    {
        let ok = srv.http_headers("GET", "/api/whoami", tok, &[("Origin", origin)], None);
        assert_eq!(ok.status, 200, "origin {origin}: {}", ok.body);
    }

    // Wrong port in Origin is refused.
    let wrong_port = format!("http://127.0.0.1:{}", srv.port + 1);
    assert_eq!(
        srv.http_headers("GET", "/api/whoami", tok, &[("Origin", &wrong_port)], None).status,
        403
    );

    // Evil Host refused (sent over raw TCP because ureq sets Host from URL).
    let raw = raw_get(srv.port, "/api/health", "evil.example", None);
    assert!(raw.starts_with("HTTP/1.1 403"), "bad Host must give 403, got: {raw}");

    let raw_api = raw_get(srv.port, "/api/whoami", "evil.example", Some(&srv.user_token));
    assert!(
        raw_api.starts_with("HTTP/1.1 403"),
        "bad Host with token must give 403, got: {raw_api}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t14_cors_preflight_and_headers() {
    let srv = TestServer::start().await;
    let tok = Some(srv.user_token.as_str());

    // Preflight OPTIONS from desktop shell origins succeeds without a token and echoes the exact origin.
    for origin in ["tauri://localhost", "http://tauri.localhost"] {
        let preflight = srv.http_headers(
            "OPTIONS",
            "/api/stream?after=1",
            None,
            &[
                ("Origin", origin),
                ("Access-Control-Request-Method", "GET"),
                ("Access-Control-Request-Headers", "Accept, Authorization, Last-Event-ID"),
            ],
            None,
        );
        assert_eq!(preflight.status, 204, "preflight for {origin}");
        assert_eq!(preflight.header("access-control-allow-origin"), Some(origin));
        assert_ne!(preflight.header("access-control-allow-origin"), Some("*"));
        let allow_headers = preflight
            .header("access-control-allow-headers")
            .unwrap_or_default()
            .to_ascii_lowercase();
        assert!(
            allow_headers.contains("authorization"),
            "missing authorization in {allow_headers}"
        );
        assert!(
            allow_headers.contains("last-event-id"),
            "missing last-event-id in {allow_headers}"
        );
        assert_eq!(preflight.header("vary"), Some("Origin"));

        let get = srv.http_headers("GET", "/api/whoami", tok, &[("Origin", origin)], None);
        assert_eq!(get.status, 200);
        assert_eq!(get.header("access-control-allow-origin"), Some(origin));
        assert_eq!(get.header("vary"), Some("Origin"));
    }

    // Disallowed origin on preflight is rejected with 403 and no Access-Control-Allow-Origin.
    let bad_preflight = srv.http_headers(
        "OPTIONS",
        "/api/whoami",
        None,
        &[("Origin", "http://evil.example"), ("Access-Control-Request-Method", "GET")],
        None,
    );
    assert_eq!(bad_preflight.status, 403);
    assert_eq!(bad_preflight.header("access-control-allow-origin"), None);
}

fn raw_get(port: u16, path: &str, host: &str, token: Option<&str>) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{auth}Connection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    resp
}

fn raw_status_line(port: u16, path: &str, host: &str, token: Option<&str>) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let auth = token.map(|t| format!("Authorization: Bearer {t}\r\n")).unwrap_or_default();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{auth}Connection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    line
}

#[tokio::test]
async fn t03_bind_listens_on_loopback_only() {
    let listener = bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    assert!(addr.ip().is_loopback(), "listener bound to non-loopback: {addr}");
}

#[derive(Clone, Copy)]
enum Expect {
    Ok,
    Forbid,
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t04_who_table_of_section_13_2() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    // Two projects with no card, for the routes that archive and link, and a folder that exists
    // for the one that registers a project (the route resolves the path it is given).
    create_project(&srv, "spare");
    let repo = tempfile::tempdir().unwrap();
    // A first version of `demo`'s specification, for the routes that read one.
    srv.store
        .save_spec(
            &Actor::Human,
            "demo",
            &NewSpec { text: "# Demo".into(), base_version: 0, note: "first".into() },
            FIXED_NOW,
        )
        .unwrap();

    // Card 1: work card claimed by worker-1.
    let work_card = srv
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
                reviewer: Some("qc".into()),
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW,
        )
        .unwrap();
    let work_claim = srv
        .store
        .claim_run(
            &Launch {
                card: work_card.id,
                kind: RunKind::Work,
                role: Some("worker".into()),
                instance: Some(1),
                harness: Some("claude-code".into()),
                entry_seq: work_card.entry_seq,
                resumed_from: None,
                session: None,
                sandboxed: true,
                trial: false,
            },
            FIXED_NOW + 1,
        )
        .unwrap();

    // Card 2: review card claimed by qc-1.
    let review_card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "rev".into(),
                description: String::new(),
                status: Some(Status::Review),
                priority: None,
                assignee: Some("worker".into()),
                reviewer: Some("qc".into()),
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW + 2,
        )
        .unwrap();
    let review_claim = srv
        .store
        .claim_run(
            &Launch {
                card: review_card.id,
                kind: RunKind::Review,
                role: Some("qc".into()),
                instance: Some(1),
                harness: Some("claude-code".into()),
                entry_seq: review_card.entry_seq,
                resumed_from: None,
                session: None,
                sandboxed: true,
                trial: false,
            },
            FIXED_NOW + 3,
        )
        .unwrap();
    srv.engine.set_reviewed_sha(review_claim.run.id, "sha-rev");

    // Card 3: open proposal.
    let prop_card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "prop".into(),
                description: String::new(),
                status: Some(Status::Backlog),
                priority: None,
                assignee: None,
                reviewer: None,
                parent_id: None,
                proposal: true,
            },
            FIXED_NOW + 4,
        )
        .unwrap();

    // Card 4: todo card for take/archive/relaunch.
    let todo_card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "todo".into(),
                description: String::new(),
                status: Some(Status::Todo),
                priority: None,
                assignee: Some("worker".into()),
                reviewer: None,
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW + 5,
        )
        .unwrap();

    // Card 5: approved card in review (for move -> done by lead).
    let approved_card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "approved".into(),
                description: String::new(),
                status: Some(Status::Review),
                priority: None,
                assignee: Some("worker".into()),
                reviewer: Some("qc".into()),
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW + 6,
        )
        .unwrap();
    srv.engine.set_branch_tip(approved_card.id, "sha-approved");
    srv.store
        .review_card(
            &Actor::Human,
            approved_card.id,
            wzdr_core::model::Verdict::Approve,
            None,
            Some("sha-approved"),
            FIXED_NOW + 7,
        )
        .unwrap();

    // Requests for answer & withdraw.
    let work_agent = Actor::Agent {
        role: "worker".into(),
        instance: 1,
        run: work_claim.run.id,
        card: work_card.id,
        kind: RunKind::Work,
        harness: "claude-code".into(),
    };
    fn trial_form() -> wzdr_core::model::RequestForm {
        wzdr_core::model::RequestForm { steps: vec!["go".into()], ..Default::default() }
    }
    fn passed() -> wzdr_core::model::RequestAnswer {
        wzdr_core::model::RequestAnswer {
            choice: Some("passed".into()),
            values: Default::default(),
            text: None,
        }
    }
    let req_for_answer = srv
        .store
        .ask(
            &work_agent,
            work_card.id,
            &wzdr_core::model::NewRequest {
                kind: RequestKind::Trial,
                text: "try it".into(),
                form: trial_form(),
                freeze: false,
            },
            FIXED_NOW + 8,
        )
        .unwrap();
    let req_for_withdraw = srv
        .store
        .ask(
            &work_agent,
            work_card.id,
            &wzdr_core::model::NewRequest {
                kind: RequestKind::Trial,
                text: "withdraw me".into(),
                form: trial_form(),
                freeze: false,
            },
            FIXED_NOW + 9,
        )
        .unwrap();

    // A request already answered, for the one who says it was applied.
    let req_for_applied = srv
        .store
        .ask(
            &work_agent,
            work_card.id,
            &wzdr_core::model::NewRequest {
                kind: RequestKind::Trial,
                text: "apply me".into(),
                form: trial_form(),
                freeze: false,
            },
            FIXED_NOW + 10,
        )
        .unwrap();
    srv.store.answer(&Actor::Human, req_for_applied.id, &passed(), FIXED_NOW + 11).unwrap();

    // A folder the repository more of `demo` is registered with.
    let more = tempfile::tempdir().unwrap();
    let u = srv.user_token.clone();
    let l = srv.lead_token.clone();
    let aw = work_claim.token.clone();
    let ar = review_claim.token.clone();

    struct Row {
        route: (&'static str, &'static str),
        path: String,
        body: Option<String>,
        agent_tok: String,
        user: Expect,
        lead: Expect,
        agent: Expect,
    }

    let role_json = json!({
        "duty": "work",
        "harness": "claude-code",
        "prompt": "do work",
        "skills": [],
        "max_instances": 2,
        "network": "host",
        "sandbox": "enforced",
        "active": true
    })
    .to_string();

    let wc: CardId = work_card.id;
    let rc: CardId = review_card.id;
    let pc: CardId = prop_card.id;
    let tc: CardId = todo_card.id;
    let ac: CardId = approved_card.id;
    let wr = work_claim.run.id;

    use Expect::*;
    let table: Vec<Row> = vec![
        Row {
            route: ("GET", "/api/health"),
            path: "/api/health".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/whoami"),
            path: "/api/whoami".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/events"),
            path: "/api/events".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/events/families"),
            path: "/api/events/families".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        // Stream is tested for auth via raw HTTP / t09 (ureq would wait for EOF on SSE).
        Row {
            route: ("GET", "/api/projects"),
            path: "/api/projects".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/projects"),
            path: "/api/projects".into(),
            body: Some(json!({"slug": "other", "name": "Other", "repo": repo.path()}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/projects/{slug}"),
            path: "/api/projects/demo".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("PATCH", "/api/projects/{slug}"),
            path: "/api/projects/demo".into(),
            body: Some(json!({"name": "Demo 2"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/projects/{slug}/archive"),
            path: "/api/projects/spare/archive".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/projects/{slug}/unarchive"),
            path: "/api/projects/spare/unarchive".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("PUT", "/api/projects/{slug}/links/{to}"),
            path: "/api/projects/demo/links/spare".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("DELETE", "/api/projects/{slug}/links/{to}"),
            path: "/api/projects/demo/links/spare".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/projects/{slug}/spec"),
            path: "/api/projects/demo/spec".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("PUT", "/api/projects/{slug}/spec"),
            path: "/api/projects/demo/spec".into(),
            body: Some(json!({"text": "# Demo, again", "base_version": 1}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/projects/{slug}/spec/versions"),
            path: "/api/projects/demo/spec/versions".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/projects/{slug}/spec/versions/{version}"),
            path: "/api/projects/demo/spec/versions/1".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/projects/{slug}/repos"),
            path: "/api/projects/demo/repos".into(),
            body: Some(json!({"path": more.path(), "name": "web"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/projects/{slug}/repos"),
            path: "/api/projects/demo/repos".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("PATCH", "/api/projects/{slug}/repos/{name}"),
            path: "/api/projects/demo/repos/web".into(),
            body: Some(json!({"verify_cmd": "make test"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("DELETE", "/api/projects/{slug}/repos/{name}"),
            path: "/api/projects/demo/repos/web".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/setup"),
            path: "/api/setup".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/config"),
            path: "/api/config".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/ops/harnesses"),
            path: "/api/ops/harnesses".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/ops/incidents"),
            path: "/api/ops/incidents".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/ops/consumption"),
            path: "/api/ops/consumption".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/ops/performance"),
            path: "/api/ops/performance".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/ops/diagnostic"),
            path: "/api/ops/diagnostic".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/roles"),
            path: "/api/roles".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("PUT", "/api/roles/{name}"),
            path: "/api/roles/worker".into(),
            body: Some(role_json),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/settings"),
            path: "/api/settings".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("PUT", "/api/settings/{key}"),
            path: "/api/settings/dispatcher.paused".into(),
            body: Some(json!({"value": "off"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/cards"),
            path: "/api/cards".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/cards"),
            path: "/api/cards".into(),
            body: Some(
                json!({"project": "demo", "title": "new prop", "proposal": true}).to_string(),
            ),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/cards/{id}"),
            path: format!("/api/cards/{wc}"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("PATCH", "/api/cards/{id}"),
            path: format!("/api/cards/{tc}"),
            body: Some(json!({"title": "edited"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/cards/{id}/move"),
            path: format!("/api/cards/{wc}/move"),
            body: Some(json!({"to": "review"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/cards/{id}/take"),
            path: format!("/api/cards/{tc}/take"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/cards/{id}/review"),
            path: format!("/api/cards/{rc}/review"),
            body: Some(json!({"verdict": "approve"}).to_string()),
            agent_tok: ar.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/cards/{id}/freeze"),
            path: format!("/api/cards/{wc}/freeze"),
            body: Some(json!({"reason": "waiting"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/cards/{id}/unfreeze"),
            path: format!("/api/cards/{wc}/unfreeze"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/cards/{id}/relaunch"),
            path: format!("/api/cards/{tc}/relaunch"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/cards/{id}/archive"),
            path: format!("/api/cards/{tc}/archive"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/cards/{id}/proposal"),
            path: format!("/api/cards/{pc}/proposal"),
            body: Some(json!({"accept": true}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/cards/{id}/comments"),
            path: format!("/api/cards/{wc}/comments"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/cards/{id}/comments"),
            path: format!("/api/cards/{wc}/comments"),
            body: Some(json!({"body": "note"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/cards/{id}/why"),
            path: format!("/api/cards/{wc}/why"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/cards/{id}/changes"),
            path: format!("/api/cards/{wc}/changes"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/cards/{id}/changes/file"),
            path: format!("/api/cards/{wc}/changes/file?path=a.txt"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/cards/{id}/runs"),
            path: format!("/api/cards/{wc}/runs"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/cards/{id}/requests"),
            path: format!("/api/cards/{wc}/requests"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/cards/{id}/requests"),
            path: format!("/api/cards/{wc}/requests"),
            body: Some(
                json!({"kind": "trial", "text": "check", "form": {"steps": ["go"]}}).to_string(),
            ),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/cards/{id}/gestures"),
            path: format!("/api/cards/{wc}/gestures"),
            body: Some(json!({"title": "Install it", "description": "apt install it"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/requests/{id}"),
            path: format!("/api/requests/{}", req_for_answer.id),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/requests/{id}/applied"),
            path: format!("/api/requests/{}/applied", req_for_applied.id),
            body: Some(json!({"note": "done"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/requests"),
            path: "/api/requests".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/requests/{id}/answer"),
            path: format!("/api/requests/{}/answer", req_for_answer.id),
            body: Some(json!({"choice": "passed"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/requests/{id}/withdraw"),
            path: format!("/api/requests/{}/withdraw", req_for_withdraw.id),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/runs"),
            path: "/api/runs".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/runs/{id}"),
            path: format!("/api/runs/{wr}"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("GET", "/api/runs/{id}/log"),
            path: format!("/api/runs/{wr}/log"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/runs/{id}/transcript"),
            path: format!("/api/runs/{wr}/transcript"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/activity"),
            path: "/api/activity".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/runs/{id}/stop"),
            path: format!("/api/runs/{wr}/stop"),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/runs/{id}/messages"),
            path: format!("/api/runs/{wr}/messages"),
            body: Some(json!({"text": "ping"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/dispatcher"),
            path: "/api/dispatcher".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
        Row {
            route: ("POST", "/api/harnesses/{id}/resume"),
            path: "/api/harnesses/claude-code/resume".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/lead/inbox"),
            path: "/api/lead/inbox".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/lead/inbox/ack"),
            path: "/api/lead/inbox/ack".into(),
            body: Some(json!({"cursor": 1}).to_string()),
            agent_tok: aw.clone(),
            user: Forbid,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/lead/wait"),
            path: "/api/lead/wait?timeout=0".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Forbid,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/lead/session"),
            path: "/api/lead/session".into(),
            body: Some(json!({"harness": "claude-code", "session": "s1"}).to_string()),
            agent_tok: aw.clone(),
            user: Forbid,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/lead/spec"),
            path: "/api/lead/spec".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/home"),
            path: "/api/home".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/logbook"),
            path: "/api/logbook?hours=12".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("GET", "/api/notes"),
            path: "/api/notes".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/notes"),
            path: "/api/notes".into(),
            body: Some(json!({"text": "a note"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/notes/{id}/card"),
            path: "/api/notes/1/card".into(),
            body: Some(json!({"project": "demo"}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/notes/{id}/discard"),
            path: "/api/notes/1/discard".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/mentions/read"),
            path: "/api/mentions/read".into(),
            body: Some(json!({}).to_string()),
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("POST", "/api/session/codes"),
            path: "/api/session/codes".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Forbid,
            agent: Forbid,
        },
        Row {
            route: ("DELETE", "/api/session"),
            path: "/api/session".into(),
            body: None,
            agent_tok: aw.clone(),
            user: Ok,
            lead: Ok,
            agent: Ok,
        },
    ];

    // Wait: GET /api/dispatcher is readable by all (including agent)! Let's fix its expectation below if needed;
    // actually let's verify every route of ROUTES except the two delivery routes and SSE stream is covered.
    let mut covered: BTreeSet<(&str, &str)> = table.iter().map(|r| r.route).collect();
    // Check SSE stream separately with raw TCP (all three tokens get 200).
    for (name, tok) in [("user", &u), ("lead", &l), ("agent", &aw)] {
        let status = raw_status_line(
            srv.port,
            "/api/stream?after=0",
            &format!("127.0.0.1:{}", srv.port),
            Some(tok),
        );
        assert!(status.starts_with("HTTP/1.1 200"), "stream for {name}: {status}");
    }
    covered.insert(("GET", "/api/stream"));

    let expected_routes: BTreeSet<(&str, &str)> = ROUTES
        .iter()
        .copied()
        .filter(|&(m, p)| {
            !((m == "POST" && p == "/api/session")
                || (m == "POST" && p == "/api/cards/{id}/deliveries")
                // The deliverables' own tests say who opens a file (`tests/deliveries.rs`).
                || (m == "GET" && p == "/api/deliverables")
                || p == "/api/deliverables/{id}/ticket"
                || p == "/api/deliverables/{id}/file")
        })
        .collect();
    assert_eq!(covered, expected_routes, "who-table must cover every non-delivery route");

    for row in table {
        let checks = [
            ("agent", row.agent_tok.as_str(), row.agent),
            ("lead", l.as_str(), row.lead),
            ("user", u.as_str(), row.user),
        ];
        for (who, tok, expect) in checks {
            if matches!(
                row.route,
                ("POST", "/api/cards/{id}/review")
                    | ("POST", "/api/cards/{id}/unfreeze")
                    | ("POST", "/api/cards/{id}/archive")
                    | ("POST", "/api/cards/{id}/proposal")
                    | ("POST", "/api/requests/{id}/withdraw")
                    | ("POST", "/api/requests/{id}/applied")
                    | ("POST", "/api/notes/{id}/card")
                    | ("POST", "/api/notes/{id}/discard")
                    | ("PUT", "/api/projects/{slug}/links/{to}")
                    | ("DELETE", "/api/projects/{slug}/links/{to}")
                    | ("PUT", "/api/projects/{slug}/spec")
            ) && who != "agent"
            {
                continue;
            }
            let reply = srv.http(row.route.0, &row.path, Some(tok), row.body.as_deref());
            match expect {
                Ok => assert!(
                    (200..300).contains(&reply.status),
                    "{who} on {} {}: expected 2xx, got {}: {}",
                    row.route.0,
                    row.path,
                    reply.status,
                    reply.body
                ),
                Forbid => assert_eq!(
                    reply.status, 403,
                    "{who} on {} {}: expected 403, got {}: {}",
                    row.route.0, row.path, reply.status, reply.body
                ),
            }
        }
    }

    // A link and its removal, once for each of the lead and the user (the same link twice is a 409).
    for (who, tok) in [("lead", &l), ("user", &u)] {
        let link = srv.http("PUT", "/api/projects/demo/links/spare", Some(tok), None);
        assert_eq!(link.status, 200, "{who} links: {}", link.body);
        let unlink = srv.http("DELETE", "/api/projects/demo/links/spare", Some(tok), None);
        assert_eq!(unlink.status, 200, "{who} unlinks: {}", unlink.body);
    }

    // A specification saved from the version that is current, once for each of the lead and the user
    // (the same base twice is a 409: the first save moved the version).
    for (who, tok, base) in [("lead", &l, 1), ("user", &u, 2)] {
        let body = json!({"text": format!("# Demo {who}"), "base_version": base}).to_string();
        let saved = srv.http("PUT", "/api/projects/demo/spec", Some(tok), Some(&body));
        assert_eq!(saved.status, 200, "{who} saves: {}", saved.body);
    }

    // The notepad's two single-use routes, on a fresh note for each of the lead and the user.
    for (who, tok) in [("lead", &l), ("user", &u)] {
        let promoted = srv.store.add_note(&Actor::Human, "to promote", FIXED_NOW + 21).unwrap();
        let reply = srv.http(
            "POST",
            &format!("/api/notes/{}/card", promoted.id),
            Some(tok),
            Some(r#"{"project":"demo"}"#),
        );
        assert_eq!(reply.status, 200, "{who} promotes a note: {}", reply.body);
        let discarded = srv.store.add_note(&Actor::Human, "to discard", FIXED_NOW + 21).unwrap();
        let reply =
            srv.http("POST", &format!("/api/notes/{}/discard", discarded.id), Some(tok), None);
        assert_eq!(reply.status, 200, "{who} discards a note: {}", reply.body);
    }
    // Single-use routes verified for lead and user on fresh targets (2xx vs 403):
    // 0. unfreeze: freeze then unfreeze as lead, then freeze then unfreeze as user.
    for (who, tok) in [("lead", &l), ("user", &u)] {
        assert_eq!(
            srv.http(
                "POST",
                &format!("/api/cards/{wc}/freeze"),
                Some(tok),
                Some(r#"{"reason":"pause"}"#),
            )
            .status,
            200
        );
        assert_eq!(
            srv.http("POST", &format!("/api/cards/{wc}/unfreeze"), Some(tok), None).status,
            200,
            "{who} unfreeze"
        );
    }
    // 1. review: fresh review card for lead, fresh for user.
    for (who, tok) in [("lead", &l), ("user", &u)] {
        let c = srv
            .store
            .create_card(
                &Actor::Human,
                &NewCard {
                    project: "demo".into(),
                    title: "rev-fresh".into(),
                    description: String::new(),
                    status: Some(Status::Review),
                    priority: None,
                    assignee: Some("worker".into()),
                    reviewer: Some("qc".into()),
                    parent_id: None,
                    proposal: false,
                },
                FIXED_NOW + 20,
            )
            .unwrap();
        let r = srv.http(
            "POST",
            &format!("/api/cards/{}/review", c.id),
            Some(tok),
            Some(r#"{"verdict":"approve"}"#),
        );
        assert_eq!(r.status, 200, "{who} review: {}", r.body);
    }
    // 2. archive: fresh todo card for lead (200), done card: lead 403, user 200.
    let c_todo = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "todo-arch".into(),
                description: String::new(),
                status: Some(Status::Todo),
                priority: None,
                assignee: None,
                reviewer: None,
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW + 20,
        )
        .unwrap();
    assert_eq!(
        srv.http("POST", &format!("/api/cards/{}/archive", c_todo.id), Some(&l), None).status,
        200
    );
    let done_reply =
        srv.http("POST", &format!("/api/cards/{ac}/move"), Some(&l), Some(r#"{"to":"done"}"#));
    assert_eq!(done_reply.status, 200, "lead validate: {}", done_reply.body);
    assert_eq!(srv.http("POST", &format!("/api/cards/{ac}/archive"), Some(&l), None).status, 403);
    assert_eq!(srv.http("POST", &format!("/api/cards/{ac}/archive"), Some(&u), None).status, 200);
    // Lead can move into review/todo, cannot reopen done.
    let c_done = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "reopen".into(),
                description: String::new(),
                status: Some(Status::Review),
                priority: None,
                assignee: Some("worker".into()),
                reviewer: None,
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW + 21,
        )
        .unwrap();
    srv.store
        .move_card(&Actor::Human, c_done.id, Status::Done, None, None, FIXED_NOW + 22)
        .unwrap();
    assert_eq!(
        srv.http(
            "POST",
            &format!("/api/cards/{}/move", c_done.id),
            Some(&l),
            Some(r#"{"to":"todo"}"#)
        )
        .status,
        403
    );
    assert_eq!(
        srv.http(
            "POST",
            &format!("/api/cards/{}/move", c_done.id),
            Some(&u),
            Some(r#"{"to":"todo"}"#)
        )
        .status,
        200
    );
    // 3. proposal & withdraw for lead and user on fresh rows.
    for (who, tok) in [("lead", &l), ("user", &u)] {
        let p = srv
            .store
            .create_card(
                &Actor::Human,
                &NewCard {
                    project: "demo".into(),
                    title: "p".into(),
                    description: String::new(),
                    status: Some(Status::Backlog),
                    priority: None,
                    assignee: None,
                    reviewer: None,
                    parent_id: None,
                    proposal: true,
                },
                FIXED_NOW + 23,
            )
            .unwrap();
        assert_eq!(
            srv.http(
                "POST",
                &format!("/api/cards/{}/proposal", p.id),
                Some(tok),
                Some(r#"{"accept":false}"#)
            )
            .status,
            200,
            "{who} triage"
        );
        let req = srv
            .store
            .ask(
                &Actor::Human,
                p.id,
                &wzdr_core::model::NewRequest {
                    kind: RequestKind::Trial,
                    text: "w".into(),
                    form: trial_form(),
                    freeze: false,
                },
                FIXED_NOW + 24,
            )
            .unwrap();
        assert_eq!(
            srv.http("POST", &format!("/api/requests/{}/withdraw", req.id), Some(tok), None).status,
            200,
            "{who} withdraw"
        );
    }
    // 3. applied: a fresh answered request for the lead, and for the user.
    for (who, tok) in [("lead", &l), ("user", &u)] {
        let req = srv
            .store
            .ask(
                &Actor::Human,
                wc,
                &wzdr_core::model::NewRequest {
                    kind: RequestKind::Trial,
                    text: "a".into(),
                    form: trial_form(),
                    freeze: false,
                },
                FIXED_NOW + 25,
            )
            .unwrap();
        srv.store.answer(&Actor::Human, req.id, &passed(), FIXED_NOW + 26).unwrap();
        assert_eq!(
            srv.http("POST", &format!("/api/requests/{}/applied", req.id), Some(tok), Some("{}"))
                .status,
            200,
            "{who} applied"
        );
    }
    // 4. Agent forbidden on non-own card and non-proposal create.
    assert_eq!(
        srv.http(
            "POST",
            "/api/cards",
            Some(&aw),
            Some(r#"{"project":"demo","title":"not prop"}"#),
        )
        .status,
        403
    );
    assert_eq!(
        srv.http(
            "POST",
            &format!("/api/cards/{tc}/comments"),
            Some(&aw),
            Some(r#"{"body":"other card"}"#),
        )
        .status,
        403
    );
    // Agent from work run cannot review.
    assert_eq!(
        srv.http(
            "POST",
            &format!("/api/cards/{rc}/review"),
            Some(&aw),
            Some(r#"{"verdict":"approve"}"#),
        )
        .status,
        403
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t12_error_classes_have_shape_and_status() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let u = srv.user_token.as_str();
    let l = srv.lead_token.as_str();

    let card = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "err".into(),
                description: String::new(),
                status: Some(Status::Backlog),
                priority: None,
                assignee: None,
                reviewer: None,
                parent_id: None,
                proposal: false,
            },
            FIXED_NOW,
        )
        .unwrap();

    let cases = [
        // 400 Invalid
        (
            srv.http(
                "POST",
                &format!("/api/cards/{}/comments", card.id),
                Some(u),
                Some(r#"{"body":"   "}"#),
            ),
            400,
            "invalid",
        ),
        // 401 Unauthorized
        (srv.http("GET", "/api/cards", None, None), 401, "unauthorized"),
        // 403 Forbidden
        (
            srv.http(
                "POST",
                "/api/projects",
                Some(l),
                Some(r#"{"slug":"x","name":"X","repo":"/tmp/x"}"#),
            ),
            403,
            "forbidden",
        ),
        // 404 NotFound
        (srv.http("GET", "/api/cards/99999", Some(u), None), 404, "not_found"),
        // 409 Conflict (unfreezing a card that is not frozen)
        (
            srv.http("POST", &format!("/api/cards/{}/unfreeze", card.id), Some(u), None),
            409,
            "conflict",
        ),
        // 500 Internal (engine failure on a non-stub route)
        (
            {
                srv.engine.fail_lead_launch("engine unavailable");
                srv.http("GET", "/api/lead/spec", Some(u), None)
            },
            500,
            "internal",
        ),
    ];

    for (reply, expected_status, expected_code) in cases {
        assert_eq!(reply.status, expected_status, "{}", reply.body);
        let v = reply.json();
        assert_eq!(v["error"]["status"], expected_status, "{}", reply.body);
        assert_eq!(v["error"]["code"], expected_code, "{}", reply.body);
        assert!(!v["error"]["message"].as_str().unwrap_or_default().is_empty());
    }

    // Wrong HTTP method on an API route also returns JSON in §7.6 shape.
    let wrong_method = srv.http("DELETE", "/api/cards", Some(u), None);
    assert_eq!(wrong_method.status, 405, "{}", wrong_method.body);
    let v = wrong_method.json();
    assert_eq!(v["error"]["status"], 405, "{}", wrong_method.body);
    assert_eq!(v["error"]["code"], "method_not_allowed", "{}", wrong_method.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t13_ui_and_api_fallback() {
    let srv = TestServer::start().await;

    let root = srv.http("GET", "/", None, None);
    assert_eq!(root.status, 200);
    assert!(!root.body.is_empty());

    let deep = srv.http("GET", "/cards/12", None, None);
    assert_eq!(deep.status, 200);
    assert_eq!(deep.body, root.body);

    let nope = srv.http("GET", "/api/nope", Some(&srv.user_token), None);
    assert_eq!(nope.status, 404);
    let v = nope.json();
    assert_eq!(v["error"]["status"], 404);
    assert_eq!(v["error"]["code"], "not_found");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_code_signs_a_page_in_with_two_halves_and_the_token_never_reaches_it() {
    let srv = TestServer::start().await;
    let tok = Some(srv.user_token.as_str());
    let made = srv.http("POST", "/api/session/codes", tok, None);
    assert_eq!(made.status, 200, "{}", made.body);
    assert_eq!(made.header("cache-control"), Some("no-store"));
    let code = made.json()["code"].as_str().unwrap().to_owned();
    assert_eq!(code.len(), 10, "{code}");

    let body = json!({ "code": code }).to_string();
    let first = srv.http("POST", "/api/session", None, Some(&body));
    assert_eq!(first.header("cache-control"), Some("no-store"));
    assert!(!first.body.contains(&srv.user_token), "no token in the answer: {}", first.body);
    let page = page_session(&first);
    let set_cookie = first.header("set-cookie").unwrap();
    let name = format!("wzdr_session_{}=", srv.port);
    let secret = page.cookie.strip_prefix(&name).expect(set_cookie);
    assert_eq!((secret.len(), page.proof.len()), (64, 64), "32 random bytes in hex, twice");
    assert_ne!(secret, srv.user_token, "the cookie is not the token");
    assert!(!first.body.contains(secret), "no script is told the cookie: {}", first.body);
    assert!(!set_cookie.contains(&page.proof), "the cookie does not carry the proof");
    for attribute in ["HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(set_cookie.contains(attribute), "{attribute} in {set_cookie}");
    }
    assert!(!set_cookie.to_ascii_lowercase().contains("domain="), "host-only: {set_cookie}");

    // The two halves are the credential: no Authorization header, `/api/whoami` answers the user.
    let me = srv.http_headers("GET", "/api/whoami", None, &page.headers(), None);
    assert_eq!(me.status, 200, "{}", me.body);
    assert_eq!(me.json()["type"], "human");

    // A code is good once.
    let again = srv.http("POST", "/api/session", None, Some(&body));
    assert_eq!(again.status, 401, "{}", again.body);

    // Another origin of the same machine, were it to hold both, reads and writes nothing: the Origin
    // guard refuses it and no CORS header ever names it.
    let other = format!("http://127.0.0.1:{}", srv.port + 1);
    let [cookie, proof] = page.headers();
    for (method, body) in [("GET", None), ("POST", Some(r#"{"project":"demo","title":"x"}"#))] {
        let headers = [cookie, proof, ("Origin", other.as_str())];
        let reply = srv.http_headers(method, "/api/cards", None, &headers, body);
        assert_eq!(reply.status, 403, "{method}: {}", reply.body);
        assert_eq!(reply.header("access-control-allow-origin"), None);
    }

    // The address of another site is refused as before.
    let foreign = srv.http_headers(
        "POST",
        "/api/session",
        None,
        &[("Origin", "http://evil.example")],
        Some(&json!({ "code": "ABCDE12345" }).to_string()),
    );
    assert_eq!(foreign.status, 403, "{}", foreign.body);
}

/// A browser hands the cookie to every port of the host: no route may take it for a credential. This
/// reads the table of the routes, so that one added later — a file, an image, a page of its own — that
/// opened to the cookie alone would be named here.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_route_opens_to_one_half_of_a_session() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let page = sign_in(&srv);
    let other = sign_in(&srv);
    let secret = page.cookie.split_once('=').unwrap().1;
    let named = |value: &str| format!("wzdr_session_{}={value}", srv.port);
    let (swapped, made_up) = (named(&page.proof), named("00"));
    let tries: [&[(&str, &str)]; 8] = [
        &[("Cookie", &page.cookie)],
        &[("Wzdr-Proof", &page.proof)],
        &[("Cookie", &page.cookie), ("Wzdr-Proof", "")],
        &[("Cookie", &page.cookie), ("Wzdr-Proof", secret)],
        &[("Cookie", &page.cookie), ("Wzdr-Proof", &other.proof)],
        &[("Cookie", &swapped), ("Wzdr-Proof", secret)],
        &[("Cookie", &made_up), ("Wzdr-Proof", &page.proof)],
        &[("Authorization", &format!("Bearer {}", page.proof))],
    ];
    let mut refused = 0;
    for &(method, path) in ROUTES {
        // The two that ask for no credential: the health, and the exchange of a code.
        if [("GET", "/api/health"), ("POST", "/api/session")].contains(&(method, path)) {
            continue;
        }
        let concrete = sample_path(path);
        for headers in tries {
            let reply = srv.http_headers(method, &concrete, None, headers, None);
            assert_eq!(reply.status, 401, "{method} {concrete} with {headers:?}: {}", reply.body);
            refused += 1;
        }
    }
    assert_eq!(refused, (ROUTES.len() - 2) * tries.len());

    // `DELETE /api/session` was among them: neither session was closed by a half of it.
    for session in [&page, &other] {
        let me = srv.http_headers("GET", "/api/whoami", None, &session.headers(), None);
        assert_eq!(me.status, 200, "{}", me.body);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cookie_another_port_set_does_not_hide_the_boards() {
    let srv = TestServer::start().await;
    let page = sign_in(&srv);
    // A cookie of the same name on a narrower path: the browser sends both, that one first.
    let both = format!("wzdr_session_{}=planted; theme=dark; {}", srv.port, page.cookie);
    let headers = [("Cookie", both.as_str()), ("Wzdr-Proof", page.proof.as_str())];
    let me = srv.http_headers("GET", "/api/whoami", None, &headers, None);
    assert_eq!(me.status, 200, "{}", me.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_typed_by_hand_opens_a_session_too_and_nothing_else_does() {
    let srv = TestServer::start().await;
    let body = json!({ "token": srv.user_token }).to_string();
    let signed = srv.http("POST", "/api/session", None, Some(&body));
    assert!(!signed.body.contains(&srv.user_token), "{}", signed.body);
    let page = page_session(&signed);
    let me = srv.http_headers("GET", "/api/whoami", None, &page.headers(), None);
    assert_eq!(me.status, 200, "{}", me.body);
    assert_eq!(me.json()["type"], "human");

    for (refused, status) in [
        (json!({ "token": "not-a-token" }), 401),
        (json!({ "code": "ABCDE12345" }), 401),
        (json!({}), 400),
        (json!({ "code": "ABCDE12345", "token": srv.user_token }), 400),
    ] {
        // Sent by a page that is signed in: a refusal leaves it so.
        let body = refused.to_string();
        let reply =
            srv.http_headers("POST", "/api/session", None, &page.headers(), Some(body.as_str()));
        assert_eq!(reply.status, status, "{refused}: {}", reply.body);
        assert_eq!(reply.header("set-cookie"), None, "{refused}");
    }
    let me = srv.http_headers("GET", "/api/whoami", None, &page.headers(), None);
    assert_eq!(me.status, 200, "{}", me.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn leaving_ends_the_session_and_clears_its_cookie() {
    let srv = TestServer::start().await;
    let page = sign_in(&srv);
    let out = srv.http_headers("DELETE", "/api/session", None, &page.headers(), None);
    assert_eq!(out.status, 204, "{}", out.body);
    let cleared = out.header("set-cookie").expect("the cookie is cleared");
    assert!(cleared.starts_with(&format!("wzdr_session_{}=;", srv.port)), "{cleared}");
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
    assert!(cleared.contains("HttpOnly") && cleared.contains("SameSite=Strict"), "{cleared}");

    // The two halves hold nothing any more.
    let after = srv.http_headers("GET", "/api/whoami", None, &page.headers(), None);
    assert_eq!(after.status, 401, "{}", after.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn signing_in_again_closes_the_session_the_browser_had() {
    let srv = TestServer::start().await;
    let old = sign_in(&srv);
    let stranger = sign_in(&srv);
    let body = json!({ "token": srv.user_token }).to_string();
    let again = srv.http_headers("POST", "/api/session", None, &old.headers(), Some(&body));
    let new = page_session(&again);
    for (session, status) in [(&old, 401), (&new, 200), (&stranger, 200)] {
        let me = srv.http_headers("GET", "/api/whoami", None, &session.headers(), None);
        assert_eq!(me.status, status, "{}", me.body);
    }
    // With the cookie alone — another server's replay — a session is not closed.
    let half = [("Cookie", new.cookie.as_str())];
    let reply = srv.http_headers("POST", "/api/session", None, &half, Some(&body));
    assert_eq!(reply.status, 200, "{}", reply.body);
    let me = srv.http_headers("GET", "/api/whoami", None, &new.headers(), None);
    assert_eq!(me.status, 200, "{}", me.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_of_one_board_is_no_credential_on_another() {
    let one = TestServer::start().await;
    let two = TestServer::start().await;
    let page = sign_in(&one);
    let secret = page.cookie.split_once('=').unwrap().1;
    // Even under the name the other board reads.
    let renamed = format!("wzdr_session_{}={secret}", two.port);
    let headers = [("Cookie", renamed.as_str()), ("Wzdr-Proof", page.proof.as_str())];
    let elsewhere = two.http_headers("GET", "/api/whoami", None, &headers, None);
    assert_eq!(elsewhere.status, 401, "{}", elsewhere.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_page_may_show_the_board_in_a_frame() {
    let srv = TestServer::start().await;
    for path in ["/", "/board", "/cards/12"] {
        let page = srv.http("GET", path, None, None);
        assert_eq!(
            page.header("content-security-policy"),
            Some("frame-ancestors 'none'"),
            "{path}"
        );
        assert_eq!(page.header("x-frame-options"), Some("DENY"), "{path}");
    }
}

/// `localhost` is also `[::1]`, where another program may hold the same port: no page lives there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_has_one_address_and_localhost_leads_to_it() {
    let srv = TestServer::start().await;
    let host = format!("localhost:{}", srv.port);
    for path in ["/", "/board?card=3"] {
        let answer = raw_get(srv.port, path, &host, None).to_ascii_lowercase();
        assert!(answer.starts_with("http/1.1 307"), "{answer}");
        let there = format!("location: http://127.0.0.1:{}{path}\r\n", srv.port);
        assert!(answer.contains(&there), "{there} in {answer}");
    }
    // The API answers there as before: it is no page, and asks for its credential.
    let answer = raw_get(srv.port, "/api/whoami", &host, Some(&srv.user_token));
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
}
