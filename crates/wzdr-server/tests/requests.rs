//! Requests and gestures over HTTP (plan I2 §7, §8, §13.1).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::{Value, json};
use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, CardId, NewCard, RunKind, Status};
use wzdr_core::snapshot::Launch;

/// The source of §7.1.
fn source() -> Value {
    json!({
      "kind": "decision",
      "text": "Which width for the tile's glyph?",
      "form": {
        "context": "Two prints came back hard to read.",
        "options": [
          {"id": "keep", "label": "Keep 11 mm", "implies": "nothing changes",
           "pros": ["no reprint"], "cons": ["still hard to read"], "recommended": false},
          {"id": "wider", "label": "Go to 12 mm", "implies": "reprint",
           "pros": ["reads well"], "cons": ["three hours"], "recommended": true}
        ],
        "why": "The reprint is cheap.",
        "fields": [{"id": "by_when", "label": "Needed by", "kind": {"type": "text"}, "required": false}],
        "links": [{"text": "the prints", "url": "https://example.org/prints"}]
      }
    })
}

fn card(srv: &TestServer, title: &str) -> CardId {
    let new = NewCard {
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
    srv.store.create_card(&Actor::Human, &new, FIXED_NOW + 1).unwrap().id
}

/// The token of a work run on `card`.
fn agent(srv: &TestServer, card: CardId, instance: u32) -> String {
    let launch = Launch {
        card,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(instance),
        harness: Some("claude-code".into()),
        entry_seq: srv.store.card(card).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    srv.store.claim_run(&launch, FIXED_NOW + 2).unwrap().token
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t14_a_request_over_http() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let (own, other) = (card(&srv, "own"), card(&srv, "other"));
    let (u, l) = (srv.user_token.clone(), srv.lead_token.clone());
    let a = agent(&srv, own, 1);
    let ask = |tok: &str, body: &Value| {
        srv.http("POST", &format!("/api/cards/{own}/requests"), Some(tok), Some(&body.to_string()))
    };

    // The source of §7.1 is accepted, and read back whole.
    let asked = ask(&a, &source());
    assert_eq!(asked.status, 201, "{}", asked.body);
    let id = asked.json()["id"].as_i64().unwrap();
    assert_eq!(asked.json()["form"]["options"][1]["id"], "wider");
    let read = srv.http("GET", &format!("/api/requests/{id}"), Some(&a), None);
    assert_eq!(read.status, 200);
    // The reading says one thing more than the asking: whether an agent applies its answer. The
    // card is the agent's own, so it is.
    let mut expected = asked.json();
    expected["agent_applies"] = json!(true);
    assert_eq!(read.json(), expected);
    // A request of another card is read all the same; an unknown one is 404.
    assert_eq!(srv.http("GET", "/api/requests/999", Some(&a), None).status, 404);

    // A wrong form: one 400 that names every problem.
    let mut wrong = source();
    wrong["form"]["options"][1]["recommended"] = json!(false);
    wrong["form"]["why"] = json!("");
    wrong["form"]["links"][0]["url"] = json!("ftp://x");
    let refused = ask(&a, &wrong);
    assert_eq!(refused.status, 400, "{}", refused.body);
    let message = refused.json()["error"]["message"].as_str().unwrap().to_owned();
    assert!(message.starts_with("the form is refused (3 problems): "), "{message}");
    for fragment in ["recommended:", "why:", "links[0].url:"] {
        assert!(message.contains(fragment), "{message}");
    }

    // Only the user answers; a value that is a list is a 400 from serde.
    let answer = json!({"choice": "wider", "values": {"by_when": "Friday"}, "text": "grey"});
    let path = format!("/api/requests/{id}/answer");
    assert_eq!(srv.http("POST", &path, Some(&l), Some(&answer.to_string())).status, 403);
    assert_eq!(srv.http("POST", &path, Some(&a), Some(&answer.to_string())).status, 403);
    let list = json!({"choice": "wider", "values": {"by_when": ["a"]}});
    assert_eq!(srv.http("POST", &path, Some(&u), Some(&list.to_string())).status, 400);
    let missing = json!({"values": {}, "text": "words only"});
    assert_eq!(srv.http("POST", &path, Some(&u), Some(&missing.to_string())).status, 400);
    let stale = json!({"choice": "wider", "values": {"nope": "x"}});
    assert_eq!(srv.http("POST", &path, Some(&u), Some(&stale.to_string())).status, 400);
    let done = srv.http("POST", &path, Some(&u), Some(&answer.to_string()));
    assert_eq!(done.status, 200, "{}", done.body);
    assert_eq!(done.json()["answer"], answer);

    // Applied: the agent of the request's card, not the agent of another one.
    let applied = format!("/api/requests/{id}/applied");
    let stranger = agent(&srv, other, 2);
    assert_eq!(srv.http("POST", &applied, Some(&stranger), Some("{}")).status, 403);
    let by_agent = srv.http("POST", &applied, Some(&a), Some(r#"{"note":"printed"}"#));
    assert_eq!(by_agent.status, 200, "{}", by_agent.body);
    assert_eq!(by_agent.json()["applied_by"], "worker-1");
    assert_eq!(by_agent.json()["applied_note"], "printed");
    assert_eq!(srv.http("POST", &applied, Some(&u), Some("{}")).status, 409);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gesture_over_http_is_a_card_of_the_user() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let (own, other) = (card(&srv, "own"), card(&srv, "other"));
    let a = agent(&srv, own, 1);
    let body =
        json!({"title": "Install the library", "description": "apt install", "freeze": true});
    let path = |card| format!("/api/cards/{card}/gestures");

    let made = srv.http("POST", &path(own), Some(&a), Some(&body.to_string()));
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.json()["assignee"], "user");
    assert_eq!(made.json()["gesture_for"], own);
    assert_eq!(srv.http("POST", &path(other), Some(&a), Some(&body.to_string())).status, 403);
    let empty = json!({"title": " ", "description": "d"});
    assert_eq!(
        srv.http("POST", &path(own), Some(&srv.user_token), Some(&empty.to_string())).status,
        400
    );

    // The user's board: `?holder=user`.
    let mine = srv.http("GET", "/api/cards?holder=user", Some(&srv.user_token), None);
    let ids: Vec<i64> =
        mine.json().as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect();
    assert_eq!(ids, [made.json()["id"].as_i64().unwrap()]);

    // The asker waits for it, and the user closing it frees the asker.
    let why = srv.http("GET", &format!("/api/cards/{own}"), Some(&a), None);
    assert_eq!(why.json()["frozen"]["until_cards"], json!([made.json()["id"]]));
}
