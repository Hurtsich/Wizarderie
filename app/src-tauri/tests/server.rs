#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../src/server.rs"]
pub mod server;

use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use server::ServerManager;

struct PidGuard {
    home: PathBuf,
}

impl Drop for PidGuard {
    fn drop(&mut self) {
        if let Ok(raw) = fs::read_to_string(self.home.join("server.json"))
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
            && let Some(pid) = val.get("pid").and_then(|v| v.as_i64())
            && pid > 0
        {
            let _ = std::process::Command::new("kill").args(["-9", &pid.to_string()]).status();
        }
    }
}

fn write_fake_wzdr(bin_dir: &Path, home: &Path) -> PathBuf {
    let script = bin_dir.join("wzdr");
    let log = home.join("starts.log");
    let body = format!(
        r#"#!/usr/bin/env bash
set -euo pipefail
echo "start" >> "{log}"
python3 -c '
import http.server, json, os, socketserver

home = {home_repr}

class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/api/health":
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b"{{\"version\":\"0.1.0\",\"schema\":1,\"started_at\":1}}")
        else:
            self.send_response(404)
            self.end_headers()
    def log_message(self, format, *args):
        pass

httpd = socketserver.TCPServer(("127.0.0.1", 0), Handler)
port = httpd.server_address[1]
with open(os.path.join(home, "token"), "w") as f:
    f.write("test-user-token\n")
with open(os.path.join(home, "server.json"), "w") as f:
    json.dump({{"pid": os.getpid(), "port": port, "started_at": 1, "version": "0.1.0"}}, f)
httpd.serve_forever()
' </dev/null >/dev/null 2>&1 &
"#,
        log = log.display(),
        home_repr = serde_json::to_string(&home.to_string_lossy().to_string()).unwrap(),
    );
    // Write and chmod in a short-lived child process so the multi-threaded test
    // process never holds a writable fd to this inode across another thread's
    // fork() -> execve() window (which causes ETXTBSY / "Text file busy").
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("cat > \"$1\" && chmod 755 \"$1\"")
        .arg("_")
        .arg(&script)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body.as_bytes()).unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "failed to write fake wzdr: {status}");
    script
}

#[tokio::test]
async fn t01_server_info_starts_once_and_returns_url() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bin = dir.path().join("bin");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let _guard = PidGuard { home: home.clone() };

    write_fake_wzdr(&bin, &home);

    let old_path = std::env::var_os("PATH").unwrap_or_default();
    let new_path =
        std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(&old_path)))
            .unwrap();

    let mgr = Arc::new(ServerManager::with_home_and_path(home.clone(), new_path));
    let (r1, r2) = tokio::join!(mgr.server_info(), mgr.server_info());

    let info1 = r1.unwrap();
    let info2 = r2.unwrap();
    assert_eq!(info1, info2);
    assert!(info1.url.starts_with("http://127.0.0.1:"));
    assert_eq!(info1.token, "test-user-token");

    let starts = fs::read_to_string(home.join("starts.log")).unwrap();
    assert_eq!(starts.lines().count(), 1);
}

#[tokio::test]
async fn t02_server_info_treats_unresponsive_server_json_as_absent() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bin = dir.path().join("bin");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let _guard = PidGuard { home: home.clone() };

    let dead_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_port = dead_listener.local_addr().unwrap().port();
    drop(dead_listener);

    fs::write(
        home.join("server.json"),
        format!(r#"{{"pid": 999999, "port": {dead_port}, "started_at": 1, "version": "0.1.0"}}"#),
    )
    .unwrap();
    fs::write(home.join("token"), "stale-token\n").unwrap();

    let fake_wzdr = write_fake_wzdr(&bin, &home);
    let mgr = ServerManager::with_home(home.clone(), Some(fake_wzdr));
    let info = mgr.server_info().await.unwrap();

    assert_ne!(info.url, format!("http://127.0.0.1:{dead_port}"));
    assert_eq!(info.token, "test-user-token");
    let starts = fs::read_to_string(home.join("starts.log")).unwrap();
    assert_eq!(starts.lines().count(), 1);
}

#[tokio::test]
async fn t03_a_stopped_server_is_not_started_again_until_the_marker_is_lifted() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bin = dir.path().join("bin");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let _guard = PidGuard { home: home.clone() };
    let fake_wzdr = write_fake_wzdr(&bin, &home);

    // What `wzdr stop` leaves, with no server answering.
    fs::write(home.join("stopped"), "stopped\n").unwrap();
    let mgr = ServerManager::with_home(home.clone(), Some(fake_wzdr));
    let error = mgr.server_info().await.unwrap_err();
    assert!(error.starts_with("server_stopped"), "{error}");
    assert!(!home.join("starts.log").exists(), "the shell started a server that was stopped");

    // The window opening lifts it: the next call starts the server.
    mgr.clear_stop_marker();
    mgr.server_info().await.unwrap();
    assert_eq!(fs::read_to_string(home.join("starts.log")).unwrap().lines().count(), 1);
}

#[tokio::test]
async fn a_failed_start_says_which_kind_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    fs::create_dir_all(&home).unwrap();

    let absent = ServerManager::with_home(home.clone(), Some(dir.path().join("no-such-wzdr")));
    let error = absent.server_info().await.unwrap_err();
    assert!(error.starts_with("binary_missing: "), "{error}");

    let failing = ServerManager::with_home(home, Some("/bin/false".into()));
    let error = failing.server_info().await.unwrap_err();
    assert!(error.starts_with("start_failed: "), "{error}");
}
