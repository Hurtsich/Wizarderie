//! The home page's data, the logbook, the notes' routes, the mentions' reading and the journal's tail
//! (plan §10, §13.1) — and the one rule of who validates, as the page reads it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::{Value, json};
use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{
    Actor, NewCard, NewGesture, NewRequest, RequestForm, RequestKind, RunKind, Status, Verdict,
};
use wzdr_core::snapshot::Launch;

const USER: Actor = Actor::Human;

fn card(srv: &TestServer, title: &str, status: Status, assignee: &str, reviewer: &str) -> i64 {
    let new = NewCard {
        project: "demo".into(),
        title: title.into(),
        description: String::new(),
        status: Some(status),
        priority: None,
        assignee: Some(assignee.into()),
        reviewer: Some(reviewer.into()),
        parent_id: None,
        proposal: false,
    };
    srv.store.create_card(&USER, &new, FIXED_NOW + 1).unwrap().id
}

/// The token of a work run on the card: an agent's.
fn agent_token(srv: &TestServer, card: i64) -> String {
    let launch = Launch {
        card,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("claude-code".into()),
        entry_seq: srv.store.card(card).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    srv.store.claim_run(&launch, FIXED_NOW + 1).unwrap().token
}

fn ids(list: &Value) -> Vec<i64> {
    list.as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t12_home_logbook_notes_mentions_and_the_tail() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let (u, l) = (srv.user_token.clone(), srv.lead_token.clone());

    // A small board: an open request, a gesture, a card the user reviews.
    let asker = card(&srv, "asker", Status::InProgress, "worker", "qc");
    let a = agent_token(&srv, asker);
    let reviewing = card(&srv, "reviewing", Status::Review, "worker", "user");
    let request = NewRequest {
        kind: RequestKind::Trial,
        text: "try it".into(),
        form: RequestForm { steps: vec!["press it".into()], ..Default::default() },
        freeze: false,
    };
    srv.store.ask(&Actor::Lead, asker, &request, FIXED_NOW + 2).unwrap();
    let gesture =
        NewGesture { title: "press the button".into(), description: "x".into(), freeze: false };
    let gesture = srv.store.ask_gesture(&Actor::Lead, asker, &gesture, FIXED_NOW + 3).unwrap();

    for token in [&u, &l] {
        let reply = srv.http("GET", "/api/home", Some(token), None);
        assert_eq!(reply.status, 200, "{}", reply.body);
        let home = reply.json();
        assert_eq!(home["awaiting"]["requests"].as_array().unwrap().len(), 1);
        assert_eq!(ids(&home["awaiting"]["reviews"]), [reviewing]);
        assert_eq!(ids(&home["awaiting"]["gestures"]), [gesture.id]);
        assert_eq!(home["count"], 3);
        assert!(home["last_event"].as_i64().unwrap() > 0);
    }
    assert_eq!(srv.http("GET", "/api/home", Some(&a), None).status, 403);

    // The logbook: three windows, nothing else.
    assert_eq!(srv.http("GET", "/api/logbook?hours=5", Some(&u), None).status, 400);
    assert_eq!(srv.http("GET", "/api/logbook?hours=abc", Some(&u), None).status, 400);
    for hours in ["", "?hours=12", "?hours=24", "?hours=72"] {
        let reply = srv.http("GET", &format!("/api/logbook{hours}"), Some(&l), None);
        assert_eq!(reply.status, 200, "{hours}: {}", reply.body);
        assert_eq!(reply.json()["truncated"], false);
    }
    assert_eq!(srv.http("GET", "/api/logbook", Some(&a), None).status, 403);

    // The notes: four routes, the agent refused everywhere.
    let note = srv.http("POST", "/api/notes", Some(&u), Some(r#"{"text":"remember this"}"#));
    assert_eq!(note.status, 200, "{}", note.body);
    let id = note.json()["id"].as_i64().unwrap();
    assert_eq!(
        srv.http("GET", "/api/notes?open=true", Some(&l), None).json().as_array().unwrap().len(),
        1
    );
    assert_eq!(srv.http("POST", "/api/notes", Some(&a), Some(r#"{"text":"x"}"#)).status, 403);
    assert_eq!(srv.http("GET", "/api/notes", Some(&a), None).status, 403);
    let body = Some(r#"{"project":"demo"}"#);
    assert_eq!(srv.http("POST", &format!("/api/notes/{id}/card"), Some(&a), body).status, 403);
    assert_eq!(srv.http("POST", &format!("/api/notes/{id}/discard"), Some(&a), None).status, 403);
    let made = srv.http("POST", &format!("/api/notes/{id}/card"), Some(&u), body);
    assert_eq!((made.status, made.json()["title"].clone()), (200, json!("remember this")));
    assert_eq!(srv.http("POST", &format!("/api/notes/{id}/card"), Some(&u), body).status, 409);

    // The mentions: the user alone reads them.
    srv.store.comment(&Actor::Lead, asker, "@user look", FIXED_NOW + 4).unwrap();
    let home = srv.http("GET", "/api/home", Some(&u), None).json();
    assert_eq!(home["awaiting"]["mentions"].as_array().unwrap().len(), 1);
    assert_eq!(srv.http("POST", "/api/mentions/read", Some(&l), Some("{}")).status, 403);
    assert_eq!(srv.http("POST", "/api/mentions/read", Some(&a), Some("{}")).status, 403);
    let read = srv.http("POST", "/api/mentions/read", Some(&u), Some("{}"));
    assert_eq!((read.status, read.json()["count"].clone()), (200, json!(1)));
    let home = srv.http("GET", "/api/home", Some(&u), None).json();
    assert!(home["awaiting"]["mentions"].as_array().unwrap().is_empty());

    // The tail: the last event; with `after`, a 400.
    let last = srv.http("GET", "/api/events?tail=1", Some(&a), None);
    assert_eq!(last.status, 200);
    let last = last.json();
    assert_eq!(last.as_array().unwrap().len(), 1);
    assert_eq!(last[0]["id"], srv.http("GET", "/api/home", Some(&u), None).json()["last_event"]);
    assert_eq!(srv.http("GET", "/api/events?tail=1&after=3", Some(&a), None).status, 400);
    let many = srv.http("GET", "/api/events?tail=5", Some(&a), None).json();
    let seen = ids(&many);
    assert_eq!(seen.len(), 5);
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t22_an_answer_says_who_applies_it_so_the_page_offers_nothing_to_do() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let u = srv.user_token.clone();

    // One answer on a card worked by a role, one on a card of the user's.
    let of_worker = card(&srv, "asked on a worker's card", Status::InProgress, "worker", "qc");
    let of_user = card(&srv, "asked on the user's card", Status::InProgress, "user", "qc");
    let question = NewRequest {
        kind: RequestKind::Trial,
        text: "try it".into(),
        form: RequestForm { steps: vec!["press it".into()], ..Default::default() },
        freeze: false,
    };
    let ids: Vec<_> = [&of_worker, &of_user]
        .iter()
        .map(|id| srv.store.ask(&Actor::Lead, **id, &question, FIXED_NOW + 2).unwrap().id)
        .collect();
    for id in &ids {
        srv.store
            .answer(
                &USER,
                *id,
                &wzdr_core::model::RequestAnswer {
                    choice: Some("passed".into()),
                    values: Default::default(),
                    text: Some("do it".into()),
                },
                FIXED_NOW + 3,
            )
            .unwrap();
    }

    // The home page's answer says who applies it: the worker's own session for the first, whoever
    // reads for the second. The request's own page says the same.
    let home = srv.http("GET", "/api/home", Some(&u), None).json();
    let seen: Vec<(i64, bool)> = home["answers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| (a["id"].as_i64().unwrap(), a["agent_applies"].as_bool().unwrap()))
        .collect();
    let mut sorted = seen.clone();
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        vec![(ids[0], true), (ids[1], false)],
        "the answers say who applies them: {home}"
    );
    for (id, expected) in [(ids[0], true), (ids[1], false)] {
        let request = srv.http("GET", &format!("/api/requests/{id}"), Some(&u), None);
        assert_eq!(request.json()["agent_applies"], expected, "request {id}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t21_a_card_the_lead_cannot_validate_is_counted_and_its_reason_says_so() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let u = srv.user_token.clone();

    // Delegation is on. Approved by the lead itself; and one the lead worked on, approved by the user.
    let by_lead = card(&srv, "approved by the lead", Status::Review, "worker", "");
    srv.store
        .review_card(&Actor::Lead, by_lead, Verdict::Approve, None, None, FIXED_NOW + 2)
        .unwrap();
    let worked = card(&srv, "worked on by the lead", Status::Review, "lead", "");
    srv.store.review_card(&USER, worked, Verdict::Approve, None, None, FIXED_NOW + 3).unwrap();
    // One the lead may validate: approved by the user, assigned to a worker.
    let fine = card(&srv, "fine", Status::Review, "worker", "");
    srv.store.review_card(&USER, fine, Verdict::Approve, None, None, FIXED_NOW + 4).unwrap();

    let home = srv.http("GET", "/api/home", Some(&u), None).json();
    let validations = home["awaiting"]["validations"].as_array().unwrap();
    let flags: Vec<(i64, bool)> = validations
        .iter()
        .map(|v| (v["card"]["id"].as_i64().unwrap(), v["lead_validates"].as_bool().unwrap()))
        .collect();
    assert_eq!(flags, [(by_lead, false), (worked, false), (fine, true)]);
    // No lead session is present: the card the lead may validate has nobody left to validate it.
    // It waits for the user like the others, and the count says so; the payload says the lead is
    // away, so the page offers the validation on the spot.
    assert_eq!(home["lead_present"], false);
    assert_eq!(home["count"], 3);

    for (id, expected) in [(by_lead, false), (worked, false), (fine, true)] {
        let why = srv.http("GET", &format!("/api/cards/{id}/why"), Some(&u), None);
        assert_eq!(why.status, 200);
        let why = why.json();
        assert_eq!(why["why"]["code"], "awaiting_validation", "{why}");
        assert_eq!(why["why"]["delegation"], expected, "card {id}: {why}");
    }
}
