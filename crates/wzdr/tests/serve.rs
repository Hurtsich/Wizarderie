//! `wzdr serve` and `wzdr stop` (tests 1–3; test 4 is a unit test of `src/serve.rs`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use wzdr_core::config::CONFIG_VERSION;

use support::{Rig, wait};

#[test]
fn t1_serve_listens_on_the_loopback_and_stops_cleanly() {
    let mut rig = Rig::new();
    let info = rig.server_json().unwrap();
    assert_eq!(info["pid"], rig.server_mut().id());
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    assert!(info["started_at"].as_i64().unwrap() > 0);
    let port = info["port"].as_u64().unwrap();

    // Another address of the loopback is free on that port: the server holds 127.0.0.1 alone.
    // Linux answers on the whole of 127/8; elsewhere the second address is not there to try.
    if cfg!(target_os = "linux") {
        TcpListener::bind(("127.0.0.2", u16::try_from(port).unwrap())).unwrap();
    }

    let status = rig.run(&["--json", "status"]).json();
    assert_eq!(status["health"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(status["dispatcher"]["max_runs"], 3);
    assert!(rig.run(&["status"]).ok().contains("sandbox:"));

    rig.run(&["stop"]).ok();
    let ended = wait("the server's end", || rig.server_mut().try_wait().unwrap());
    assert!(ended.success(), "{ended}");
    assert!(!rig.home.join("server.json").exists());
    assert_eq!(rig.run(&["status"]).code, 3);
    assert_eq!(rig.run(&["stop"]).code, 3);
}

#[test]
fn t1_stop_folds_the_journal_into_the_database_file() {
    let mut rig = Rig::new();
    rig.run(&["stop"]).ok();
    let ended = wait("the server's end", || rig.server_mut().try_wait().unwrap());
    assert!(ended.success(), "{ended}");
    let wal = std::fs::metadata(rig.home.join("wzdr.db-wal")).map_or(0, |m| m.len());
    assert_eq!(wal, 0, "the write-ahead file still holds the board after a clean stop");
    assert!(std::fs::metadata(rig.home.join("wzdr.db")).unwrap().len() > 4096);
}

#[test]
fn t1_stop_leaves_a_marker_that_the_next_serve_lifts() {
    let mut rig = Rig::new();
    rig.run(&["stop"]).ok();
    wait("the server's end", || rig.server_mut().try_wait().unwrap());
    assert!(rig.home.join("stopped").exists(), "stop left no marker for the desktop shell");

    let started = rig.run(&["--json", "serve", "--port", "0", "--detach"]);
    assert_eq!(started.code, 0, "{}", started.err);
    assert!(!rig.home.join("stopped").exists(), "an explicit start did not lift the marker");
    rig.run(&["stop"]).ok();
}

#[test]
fn t1_a_busy_port_names_the_server_of_the_file() {
    let rig = Rig::bare();
    std::fs::create_dir_all(&rig.home).unwrap();
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let left = format!(r#"{{"pid":4242,"port":{port},"started_at":1,"version":"0"}}"#);
    std::fs::write(rig.home.join("server.json"), left).unwrap();

    let refused = rig.run(&["serve", "--port", &port.to_string()]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(refused.err.contains("pid 4242"), "{}", refused.err);

    // And `stop` signals no pid of a file that no server holds.
    assert_eq!(rig.run(&["stop"]).code, 3);
    assert!(!rig.home.join("server.json").exists());
}

#[test]
fn t2_detach_returns_once_healthy_and_a_second_serve_is_refused() {
    let rig = Rig::bare();
    let started = rig.run(&["--json", "serve", "--port", "0", "--detach"]);
    assert_eq!((started.code, started.out.as_str()), (0, ""), "{}", started.err);
    let said = started.err;
    let info = rig.server_json().unwrap();
    let pid = info["pid"].to_string();
    assert!(said.contains(&format!("pid {pid}")), "{said}");
    // It answers already: no wait here.
    rig.run(&["status"]).ok();
    // In a session of its own: what ends the caller's terminal does not reach it.
    if cfg!(target_os = "linux") {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let session = stat.rsplit_once(") ").unwrap().1.split(' ').nth(3).unwrap();
        assert_eq!(session, pid, "{stat}");
    }
    assert!(std::fs::read_to_string(rig.home.join("server.log")).unwrap().contains("serving on"));

    for again in [&["serve", "--port", "0"][..], &["serve", "--port", "0", "--detach"][..]] {
        let refused = rig.run(again);
        assert_eq!(refused.code, 1, "{}", refused.err);
        assert!(refused.err.contains(&format!("pid {pid}")), "{}", refused.err);
        // Said at once, not as the end of a second server that was started to find it out.
        assert!(refused.err.starts_with("wzdr: a server is already running"), "{}", refused.err);
    }
    assert_eq!(rig.server_json().unwrap(), info);

    let stopped = rig.run(&["--json", "stop"]);
    assert_eq!((stopped.code, stopped.out.as_str()), (0, ""), "{}", stopped.err);
    assert!(!rig.home.join("server.json").exists());
}

#[test]
fn t3_the_first_start_writes_the_config_and_the_tokens() {
    let rig = Rig::new();
    let config = std::fs::read_to_string(rig.home.join("config.toml")).unwrap();
    assert!(config.contains(&format!("config_version = {CONFIG_VERSION}\n")), "{config}");
    for name in ["token", "lead.token"] {
        let held = std::fs::metadata(rig.home.join(name)).unwrap();
        assert_eq!(held.permissions().mode() & 0o777, 0o600, "{name}");
    }
    assert_ne!(rig.token(), rig.lead_token());
    assert_eq!(rig.token().len(), 64);
    assert_eq!(rig.run(&["token"]).ok().trim(), rig.token());
    assert_eq!(rig.run(&["--json", "token"]).json()["token"], rig.token());
    assert!(rig.journal().contains(&"server.started".to_owned()));
    // The tokens are printed to nobody else.
    let log = std::fs::read_to_string(rig.root.join("serve.log")).unwrap();
    assert!(!log.contains(&rig.token()) && !log.contains(&rig.lead_token()), "{log}");
}
