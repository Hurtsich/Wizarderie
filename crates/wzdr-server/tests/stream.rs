//! Test 9: SSE stream replays existing events, follows live ones without gaps/duplicates,
//! skips seen events on reconnect with `after` / `Last-Event-ID`, sends its trailing comments after
//! the last event then a keep-alive every 15 s, and terminates cleanly on server shutdown.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::time::{Duration, Instant};

use support::{FIXED_NOW, TestServer, create_project};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use wzdr_core::model::{Actor, NewCard, Status};

async fn open_sse(
    port: u16,
    path: &str,
    credential: &str,
    last_event_id: Option<i64>,
) -> (Lines<BufReader<OwnedReadHalf>>, OwnedWriteHalf) {
    let stream = TcpStream::connect(format!("127.0.0.1:{port}")).await.unwrap();
    let (reader, mut writer) = stream.into_split();
    let extra = last_event_id.map_or(String::new(), |id| format!("Last-Event-ID: {id}\r\n"));
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{credential}{extra}\r\n");
    writer.write_all(req.as_bytes()).await.unwrap();

    let mut lines = BufReader::new(reader).lines();
    let status = lines.next_line().await.unwrap().unwrap();
    assert!(status.starts_with("HTTP/1.1 200"), "unexpected SSE status: {status}");
    while let Some(line) = lines.next_line().await.unwrap() {
        if line.is_empty() {
            break;
        }
    }
    (lines, writer)
}

/// The `Authorization` line a token travels in.
fn bearer(token: &str) -> String {
    format!("Authorization: Bearer {token}\r\n")
}

async fn next_event(
    lines: &mut Lines<BufReader<OwnedReadHalf>>,
    timeout: Duration,
) -> (i64, serde_json::Value) {
    tokio::time::timeout(timeout, async {
        let mut id: Option<i64> = None;
        let mut data: Option<String> = None;
        while let Some(line) = lines.next_line().await.unwrap() {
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
        panic!("SSE stream closed before expected event");
    })
    .await
    .expect("timed out waiting for SSE event")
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
    let (mut rx1, _w1) = open_sse(srv.port, "/api/stream", &bearer(&srv.user_token), None).await;
    let (id1, ev1) = next_event(&mut rx1, Duration::from_secs(3)).await;
    let (id2, ev2) = next_event(&mut rx1, Duration::from_secs(3)).await;
    assert_eq!(id1, 1);
    assert_eq!(ev1["kind"], "project.created");
    assert_eq!(id2, 2);
    assert_eq!(ev2["kind"], "card.created");

    // Events written after connecting arrive once each in id order.
    srv.store.comment(&Actor::Human, c.id, "first", FIXED_NOW + 1).unwrap();
    srv.store.move_card(&Actor::Human, c.id, Status::Todo, None, None, FIXED_NOW + 2).unwrap();

    let (id3, ev3) = next_event(&mut rx1, Duration::from_secs(3)).await;
    let (id4, ev4) = next_event(&mut rx1, Duration::from_secs(3)).await;
    assert_eq!(id3, 3);
    assert_eq!(ev3["kind"], "card.commented");
    assert_eq!(id4, 4);
    assert_eq!(ev4["kind"], "card.moved");

    // Reconnecting with `after=2` skips 1 and 2, delivers 3 and 4, then live 5.
    let (mut rx2, _w2) =
        open_sse(srv.port, "/api/stream?after=2", &bearer(&srv.user_token), None).await;
    let (r_id3, _) = next_event(&mut rx2, Duration::from_secs(3)).await;
    let (r_id4, _) = next_event(&mut rx2, Duration::from_secs(3)).await;
    assert_eq!((r_id3, r_id4), (3, 4));

    srv.store.comment(&Actor::Human, c.id, "second", FIXED_NOW + 3).unwrap();
    let (r_id5, ev5) = next_event(&mut rx2, Duration::from_secs(3)).await;
    assert_eq!(r_id5, 5);
    assert_eq!(ev5["kind"], "card.commented");

    // `Last-Event-ID` takes precedence over `?after=` when reconnecting on the same URL.
    let (mut rx3, _w3) =
        open_sse(srv.port, "/api/stream?after=0", &bearer(&srv.user_token), Some(4)).await;
    let (l_id5, _) = next_event(&mut rx3, Duration::from_secs(3)).await;
    assert_eq!(l_id5, 5);

    // Comments trail the last event, each in a write of its own: a WebKit page holds the end of an
    // event until the next bytes arrive. The first within a second, the four of them within four,
    // then the keep-alive, 15 s after the last one.
    let event = Instant::now();
    let mut comments = Vec::new();
    while comments.len() < 5 {
        let line = tokio::time::timeout(Duration::from_secs(17), rx3.next_line())
            .await
            .expect("a comment within 17 s")
            .unwrap()
            .expect("the stream stays open");
        if line.starts_with(':') {
            comments.push(event.elapsed());
        }
    }
    assert!(comments[0] < Duration::from_secs(1), "first trailing comment at {:?}", comments[0]);
    assert!(comments[3] < Duration::from_secs(4), "fourth trailing comment at {:?}", comments[3]);
    let idle = comments[4] - comments[3];
    assert!(
        idle > Duration::from_secs(14) && idle < Duration::from_millis(16_500),
        "keep-alive {idle:?} after the last trailing comment"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t09b_serve_shutdown_closes_open_stream() {
    let mut srv = TestServer::start().await;
    create_project(&srv, "demo");
    let (mut lines, _writer) =
        open_sse(srv.port, "/api/stream?after=0", &bearer(&srv.user_token), None).await;
    // Wait until the initial replay has completed so the stream task is parked in its live loop.
    let (id1, _) = next_event(&mut lines, Duration::from_secs(3)).await;
    assert_eq!(id1, 1);

    let stopped = tokio::time::timeout(Duration::from_secs(3), srv.shutdown()).await;
    assert!(matches!(stopped, Ok(Ok(()))), "serve did not return on shutdown: {stopped:?}");

    // What may still be on the wire: the comments that trail the event (the first leaves 20 ms after
    // it, so before or after the shutdown), each in a chunk of its own, then the last chunk.
    let ended = tokio::time::timeout(Duration::from_secs(2), async {
        let mut last_chunk = false;
        while let Some(line) = lines.next_line().await.unwrap() {
            if line.is_empty() {
                continue;
            }
            assert!(!last_chunk, "line after the last chunk: {line:?}");
            match usize::from_str_radix(&line, 16) {
                Ok(0) => last_chunk = true,
                Ok(_) => {
                    let body = lines.next_line().await.unwrap().unwrap_or_default();
                    assert!(body.starts_with(':'), "unexpected chunk after shutdown: {body:?}");
                }
                Err(_) => panic!("unexpected trailing line after shutdown: {line:?}"),
            }
        }
        last_chunk
    })
    .await
    .expect("SSE client did not observe EOF after shutdown");
    assert!(ended, "the stream was cut before its last chunk");
}

/// The session cookie a page gets from `wzdr open`: a code of the user, spent once.
fn session_cookie(srv: &TestServer) -> String {
    let made = srv.http("POST", "/api/session/codes", Some(&srv.user_token), None);
    let code = made.json()["code"].as_str().unwrap().to_owned();
    let body = serde_json::json!({ "code": code }).to_string();
    let signed = srv.http("POST", "/api/session", None, Some(&body));
    assert_eq!(signed.status, 204, "{}", signed.body);
    signed.header("set-cookie").unwrap().split(';').next().unwrap().to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t09c_signing_out_ends_the_stream_of_the_session() {
    let srv = TestServer::start().await;
    create_project(&srv, "demo");
    let cookie = session_cookie(&srv);
    let credential = format!("Cookie: {cookie}\r\n");
    let (mut lines, _writer) = open_sse(srv.port, "/api/stream?after=0", &credential, None).await;
    let (id1, _) = next_event(&mut lines, Duration::from_secs(3)).await;
    assert_eq!(id1, 1);

    // Leaving the board closes the session: its stream ends at once, without waiting for the next
    // event or the 15 s keep-alive.
    let out = srv.http_headers("DELETE", "/api/session", None, &[("Cookie", &cookie)], None);
    assert_eq!(out.status, 204, "{}", out.body);
    let ended = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(line) = lines.next_line().await.unwrap() {
            // The body is chunked: `0` is the last chunk, the response is over.
            if line == "0" {
                return true;
            }
        }
        true
    })
    .await
    .expect("the stream ended with the session");
    assert!(ended);
}
