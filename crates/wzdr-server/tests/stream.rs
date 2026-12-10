//! Test 9: SSE stream replays existing events, follows live ones without gaps/duplicates,
//! skips seen events on reconnect with `after`, and sends a keep-alive comment within 16 s.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::io::{BufRead, BufReader};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use support::{FIXED_NOW, TestServer, create_project};
use wzdr_core::model::{Actor, NewCard, Status};

fn open_sse(url: String, token: String) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let agent = ureq::config::Config::builder()
            .timeout_global(Some(Duration::from_secs(25)))
            .build()
            .new_agent();
        let resp =
            agent.get(&url).header("Authorization", &format!("Bearer {token}")).call().unwrap();
        assert_eq!(resp.status().as_u16(), 200);
        let reader = BufReader::new(resp.into_body().into_reader());
        for line in reader.lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

fn next_event(rx: &mpsc::Receiver<String>, timeout: Duration) -> (i64, serde_json::Value) {
    let deadline = Instant::now() + timeout;
    let mut id: Option<i64> = None;
    let mut data: Option<String> = None;
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        assert!(!rem.is_zero(), "timed out waiting for SSE event");
        let line = rx.recv_timeout(rem).expect("SSE line before timeout");
        if line.is_empty() {
            if let (Some(id), Some(data)) = (id.take(), data.take()) {
                let json = serde_json::from_str(&data).unwrap();
                return (id, json);
            }
        } else if let Some(rest) = line.strip_prefix("id:") {
            id = Some(rest.trim().parse().unwrap());
        } else if let Some(rest) = line.strip_prefix("data:") {
            data = Some(rest.trim().to_owned());
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t09_stream_replay_live_after_and_keepalive() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let c = srv
        .store
        .create_card(
            &Actor::Human,
            &NewCard {
                project: "demo".into(),
                title: "sse".into(),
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

    // Events 1 (project.created) and 2 (card.created) exist before connecting.
    let rx1 = open_sse(srv.url("/api/stream"), srv.user_token.clone());
    let (id1, ev1) = next_event(&rx1, Duration::from_secs(3));
    let (id2, ev2) = next_event(&rx1, Duration::from_secs(3));
    assert_eq!(id1, 1);
    assert_eq!(ev1["kind"], "project.created");
    assert_eq!(id2, 2);
    assert_eq!(ev2["kind"], "card.created");

    // Events written after connecting arrive once each in id order.
    srv.store.comment(&Actor::Human, c.id, "first", FIXED_NOW + 1).unwrap();
    srv.store.move_card(&Actor::Human, c.id, Status::Todo, None, None, FIXED_NOW + 2).unwrap();

    let (id3, ev3) = next_event(&rx1, Duration::from_secs(3));
    let (id4, ev4) = next_event(&rx1, Duration::from_secs(3));
    assert_eq!(id3, 3);
    assert_eq!(ev3["kind"], "card.commented");
    assert_eq!(id4, 4);
    assert_eq!(ev4["kind"], "card.moved");

    // Reconnecting with `after=2` skips 1 and 2, delivers 3 and 4, then live 5.
    let rx2 = open_sse(srv.url("/api/stream?after=2"), srv.user_token.clone());
    let (r_id3, _) = next_event(&rx2, Duration::from_secs(3));
    let (r_id4, _) = next_event(&rx2, Duration::from_secs(3));
    assert_eq!((r_id3, r_id4), (3, 4));

    srv.store.comment(&Actor::Human, c.id, "second", FIXED_NOW + 3).unwrap();
    let (r_id5, ev5) = next_event(&rx2, Duration::from_secs(3));
    assert_eq!(r_id5, 5);
    assert_eq!(ev5["kind"], "card.commented");

    // Keep-alive comment arrives within 16 s while idle.
    let deadline = Instant::now() + Duration::from_secs(16);
    let mut got_keepalive = false;
    while Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(Instant::now());
        if let Ok(line) = rx2.recv_timeout(rem)
            && line.starts_with(':')
        {
            got_keepalive = true;
            break;
        }
    }
    assert!(got_keepalive, "expected an SSE keep-alive comment within 16 s");
}
