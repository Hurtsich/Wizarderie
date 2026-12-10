#![allow(clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
#[path = "../src/server.rs"]
pub mod server;

#[path = "../src/lead.rs"]
pub mod lead;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lead::{DataSink, LeadLaunchSpec, LeadManager};

fn cat_spec(cwd: &str) -> LeadLaunchSpec {
    LeadLaunchSpec {
        program: "sh".to_owned(),
        args: vec!["-c".to_owned(), "printf 'PID:%s\\n' \"$$\"; exec cat".to_owned()],
        env: vec![("PATH".to_owned(), std::env::var("PATH").unwrap_or_default())],
        cwd: cwd.to_owned(),
        resumed: false,
    }
}

fn collect_sink() -> (DataSink, Arc<Mutex<Vec<u8>>>) {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let buf_clone = Arc::clone(&buf);
    let sink: DataSink = Arc::new(move |bytes| {
        if !bytes.is_empty() {
            buf_clone.lock().unwrap().extend_from_slice(bytes);
        }
    });
    (sink, buf)
}

fn wait_for_bytes(buf: &Arc<Mutex<Vec<u8>>>, needle: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let text = String::from_utf8_lossy(&buf.lock().unwrap()).into_owned();
        if text.contains(needle) {
            return text;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {needle:?} in {text:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn extract_pid(text: &str) -> u32 {
    text.lines().find_map(|line| line.strip_prefix("PID:")).unwrap().trim().parse::<u32>().unwrap()
}

#[test]
fn t03_lead_start_echoes_and_reattaches_with_scrollback() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_string_lossy().to_string();
    let mgr = LeadManager::new();

    let (sink1, buf1) = collect_sink();
    let first = mgr.start_with(80, 24, sink1, || Ok(cat_spec(&cwd))).unwrap();
    assert!(!first.resumed);
    assert!(first.scrollback.is_empty());

    let out1 = wait_for_bytes(&buf1, "PID:");
    let pid1 = extract_pid(&out1);

    mgr.write(b"hello-lead\n").unwrap();
    let out1 = wait_for_bytes(&buf1, "hello-lead");
    assert!(out1.contains("hello-lead"));

    let (sink2, buf2) = collect_sink();
    let second =
        mgr.start_with(80, 24, sink2, || panic!("must not fetch spec on reattach")).unwrap();
    assert!(second.resumed);
    let scrollback = String::from_utf8_lossy(&second.scrollback);
    assert!(scrollback.contains(&format!("PID:{pid1}")));
    assert!(scrollback.contains("hello-lead"));

    mgr.write(b"after-reattach\n").unwrap();
    let out2 = wait_for_bytes(&buf2, "after-reattach");
    assert!(!out2.contains("PID:"), "reattach must not spawn a second process");

    mgr.stop();
}

#[test]
fn t04_lead_stop_ends_process_and_next_start_spawns_new() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_string_lossy().to_string();
    let mgr = LeadManager::new();

    let (sink1, buf1) = collect_sink();
    mgr.start_with(80, 24, sink1, || Ok(cat_spec(&cwd))).unwrap();
    let pid1 = extract_pid(&wait_for_bytes(&buf1, "PID:"));

    mgr.stop();
    assert!(mgr.write(b"nope\n").is_err());

    let (sink2, buf2) = collect_sink();
    let restarted = mgr.start_with(80, 24, sink2, || Ok(cat_spec(&cwd))).unwrap();
    assert!(!restarted.resumed);
    let pid2 = extract_pid(&wait_for_bytes(&buf2, "PID:"));
    assert_ne!(pid1, pid2);

    mgr.stop();
}
