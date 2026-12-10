#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use wzdr_pty::{PtyCommand, PtyError, PtySession, PtySize, SCROLLBACK_BYTES};

type OutputBuffer = Arc<(Mutex<Vec<u8>>, Condvar)>;
type DataCallback = Box<dyn FnMut(&[u8]) + Send + 'static>;

fn new_output_buffer() -> (OutputBuffer, DataCallback) {
    let shared = Arc::new((Mutex::new(Vec::new()), Condvar::new()));
    let writer = Arc::clone(&shared);
    let cb = Box::new(move |chunk: &[u8]| {
        let (lock, cvar) = &*writer;
        let mut buf = lock.lock().unwrap();
        buf.extend_from_slice(chunk);
        cvar.notify_all();
    });
    (shared, cb)
}

fn wait_for_output<F>(buf: &OutputBuffer, timeout: Duration, mut pred: F) -> Vec<u8>
where
    F: FnMut(&[u8]) -> bool,
{
    let (lock, cvar) = &**buf;
    let deadline = Instant::now() + timeout;
    let mut guard = lock.lock().unwrap();
    while !pred(&guard) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(
            !remaining.is_zero(),
            "timed out waiting for PTY output: {:?}",
            String::from_utf8_lossy(&guard)
        );
        let (next_guard, _) = cvar.wait_timeout(guard, remaining).unwrap();
        guard = next_guard;
    }
    guard.clone()
}

fn wait_for_exit(session: &PtySession, timeout: Duration) -> i32 {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(code) = session.exit_code() {
            return code;
        }
        assert!(Instant::now() < deadline, "timed out waiting for PTY child exit");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn cmd_in(dir: &tempfile::TempDir, program: &str, args: &[&str]) -> PtyCommand {
    PtyCommand {
        program: program.to_string(),
        args: args.iter().map(|s| (*s).to_string()).collect(),
        env: Vec::new(),
        cwd: dir.path().to_string_lossy().into_owned(),
    }
}

#[test]
fn t1_spawn_collects_output_and_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let (out, on_data) = new_output_buffer();
    let session = PtySession::spawn(
        &cmd_in(&dir, "sh", &["-c", "printf hello"]),
        PtySize { cols: 80, rows: 24 },
        on_data,
    )
    .unwrap();

    let received = wait_for_output(&out, Duration::from_secs(5), |b| b == b"hello");
    assert_eq!(received, b"hello");
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)), 0);
    assert_eq!(session.scrollback(), b"hello");
}

#[test]
fn t2_write_echoes_and_close_sends_sighup() {
    let dir = tempfile::tempdir().unwrap();
    let (out, on_data) = new_output_buffer();
    let session =
        PtySession::spawn(&cmd_in(&dir, "cat", &[]), PtySize { cols: 80, rows: 24 }, on_data)
            .unwrap();

    assert_eq!(session.exit_code(), None);
    session.write(b"abc\n").unwrap();

    let received =
        wait_for_output(&out, Duration::from_secs(5), |b| b.windows(3).any(|w| w == b"abc"));
    assert!(received.windows(3).any(|w| w == b"abc"));

    session.close();
    session.close(); // idempotent

    let code = wait_for_exit(&session, Duration::from_secs(5));
    assert_ne!(code, 0);
    assert!(matches!(session.write(b"more\n"), Err(PtyError::Closed)));
    assert!(matches!(session.resize(PtySize { cols: 100, rows: 30 }), Err(PtyError::Closed)));
}

#[test]
fn t3_resize_updates_terminal_size() {
    let dir = tempfile::tempdir().unwrap();
    let (out, on_data) = new_output_buffer();
    let session = PtySession::spawn(
        &cmd_in(&dir, "sh", &["-c", "read _; stty size"]),
        PtySize { cols: 80, rows: 24 },
        on_data,
    )
    .unwrap();

    session.resize(PtySize { cols: 132, rows: 45 }).unwrap();
    session.write(b"\n").unwrap();

    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)), 0);
    let received = wait_for_output(&out, Duration::from_secs(5), |b| {
        String::from_utf8_lossy(b).contains("45 132")
    });
    assert!(String::from_utf8_lossy(&received).contains("45 132"));
}

#[test]
fn t4_scrollback_keeps_last_256_kib() {
    let dir = tempfile::tempdir().unwrap();
    let (out, on_data) = new_output_buffer();
    let script = "head -c 204800 /dev/zero | tr '\\0' 'A'; head -c 102400 /dev/zero | tr '\\0' 'B'; printf TAIL_END";
    let session = PtySession::spawn(
        &cmd_in(&dir, "sh", &["-c", script]),
        PtySize { cols: 80, rows: 24 },
        on_data,
    )
    .unwrap();

    let expected_total = 300 * 1024 + b"TAIL_END".len();
    let received = wait_for_output(&out, Duration::from_secs(10), |b| b.len() >= expected_total);
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)), 0);
    assert_eq!(received.len(), expected_total);

    let scrollback = session.scrollback();
    assert_eq!(scrollback.len(), SCROLLBACK_BYTES);
    assert_eq!(scrollback, &received[received.len() - SCROLLBACK_BYTES..]);
    assert!(scrollback.starts_with(b"AAA"));
    assert!(scrollback.ends_with(b"TAIL_END"));
}

#[test]
fn t5_environment_contains_only_given_vars_and_term() {
    let dir = tempfile::tempdir().unwrap();
    let (out, on_data) = new_output_buffer();
    let mut cmd = cmd_in(&dir, "env", &[]);
    cmd.env = vec![("WZDR_TEST_ENV".to_string(), "sentinel_value".to_string())];

    let session = PtySession::spawn(&cmd, PtySize { cols: 80, rows: 24 }, on_data).unwrap();
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)), 0);

    let received = wait_for_output(&out, Duration::from_secs(5), |b| {
        let s = String::from_utf8_lossy(b);
        s.contains("TERM=xterm-256color")
            && s.contains("WZDR_TEST_ENV=sentinel_value")
            && s.ends_with('\n')
    });

    let text = String::from_utf8(received).unwrap();
    let lines: HashSet<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "unexpected env lines: {lines:?}");
    assert!(lines.contains("TERM=xterm-256color"));
    assert!(lines.contains("WZDR_TEST_ENV=sentinel_value"));

    for (key, _) in std::env::vars() {
        if key != "TERM" && key != "WZDR_TEST_ENV" {
            let prefix = format!("{key}=");
            assert!(
                !lines.iter().any(|l| l.starts_with(&prefix)),
                "parent env var leaked into child: {key}"
            );
        }
    }
}

#[test]
fn t6_missing_program_returns_spawn_error() {
    let dir = tempfile::tempdir().unwrap();
    let (_, on_data) = new_output_buffer();
    let res = PtySession::spawn(
        &cmd_in(&dir, "wzdr-nonexistent-program-xyz", &[]),
        PtySize { cols: 80, rows: 24 },
        on_data,
    );
    assert!(matches!(res, Err(PtyError::Spawn(_))));
}

#[test]
fn t7_dropping_session_sends_sighup() {
    let dir = tempfile::tempdir().unwrap();
    let (out, on_data) = new_output_buffer();
    let session = PtySession::spawn(
        &cmd_in(
            &dir,
            "sh",
            &[
                "-c",
                "trap 'touch hupped; exit 0' HUP; printf READY; while true; do sleep 0.05; done",
            ],
        ),
        PtySize { cols: 80, rows: 24 },
        on_data,
    )
    .unwrap();

    wait_for_output(&out, Duration::from_secs(5), |b| b.windows(5).any(|w| w == b"READY"));
    drop(session);

    let marker = dir.path().join("hupped");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !marker.exists() {
        assert!(Instant::now() < deadline, "child did not receive SIGHUP on drop");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn kill_pid_file(path: &std::path::Path) {
    if let Ok(text) = std::fs::read_to_string(path)
        && let Ok(pid) = text.trim().parse::<u32>()
    {
        let _ = std::process::Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

#[test]
fn t8_drop_is_bounded_when_grandchild_holds_tty() {
    let dir = tempfile::tempdir().unwrap();
    let (out, on_data) = new_output_buffer();
    let session = PtySession::spawn(
        &cmd_in(&dir, "sh", &["-c", "trap '' HUP; sleep 5 & echo $! > bg.pid; echo READY"]),
        PtySize { cols: 80, rows: 24 },
        on_data,
    )
    .unwrap();

    wait_for_output(&out, Duration::from_secs(5), |b| b.windows(5).any(|w| w == b"READY"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)), 0);

    let start = Instant::now();
    drop(session);
    let elapsed = start.elapsed();
    kill_pid_file(&dir.path().join("bg.pid"));
    assert!(elapsed < Duration::from_secs(2), "drop blocked for {elapsed:?}");
}

#[test]
fn t9_no_on_data_after_close_when_child_ignores_sighup() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let dir = tempfile::tempdir().unwrap();
    let after_close = Arc::new(AtomicBool::new(false));
    let post_close_bytes = Arc::new(AtomicUsize::new(0));
    let total_bytes = Arc::new(AtomicUsize::new(0));
    let (out, mut inner_cb) = new_output_buffer();

    let after_close_cb = Arc::clone(&after_close);
    let post_close_cb = Arc::clone(&post_close_bytes);
    let total_cb = Arc::clone(&total_bytes);
    let on_data: DataCallback = Box::new(move |chunk: &[u8]| {
        if after_close_cb.load(Ordering::SeqCst) {
            post_close_cb.fetch_add(chunk.len(), Ordering::SeqCst);
        }
        total_cb.fetch_add(chunk.len(), Ordering::SeqCst);
        inner_cb(chunk);
    });

    let session = PtySession::spawn(
        &cmd_in(
            &dir,
            "sh",
            &["-c", "echo $$ > child.pid; trap '' HUP; while true; do printf x; sleep 0.02; done"],
        ),
        PtySize { cols: 80, rows: 24 },
        on_data,
    )
    .unwrap();

    wait_for_output(&out, Duration::from_secs(5), |b| b.contains(&b'x'));

    let start = Instant::now();
    session.close();
    let elapsed = start.elapsed();
    after_close.store(true, Ordering::SeqCst);

    std::thread::sleep(Duration::from_millis(300));
    let leaked = post_close_bytes.load(Ordering::SeqCst);
    drop(session);
    kill_pid_file(&dir.path().join("child.pid"));

    assert!(elapsed < Duration::from_secs(2), "close blocked for {elapsed:?}");
    assert_eq!(leaked, 0, "received {leaked} bytes via on_data after close()");
}

#[test]
fn t10_close_returns_and_signals_during_blocked_write() {
    let dir = tempfile::tempdir().unwrap();
    let (out, on_data) = new_output_buffer();
    let session = Arc::new(
        PtySession::spawn(
            &cmd_in(&dir, "sh", &["-c", "stty raw -echo; printf R; exec sleep 5"]),
            PtySize { cols: 80, rows: 24 },
            on_data,
        )
        .unwrap(),
    );

    wait_for_output(&out, Duration::from_secs(5), |b| b.contains(&b'R'));

    let (tx, rx) = std::sync::mpsc::channel();
    let writer_session = Arc::clone(&session);
    std::thread::spawn(move || {
        let res = writer_session.write(&vec![b'a'; 65536]);
        let _ = tx.send(res);
    });
    std::thread::sleep(Duration::from_millis(200));

    let start = Instant::now();
    let (close_tx, close_rx) = std::sync::mpsc::channel();
    let close_session = Arc::clone(&session);
    std::thread::spawn(move || {
        close_session.close();
        let _ = close_tx.send(());
    });
    close_rx.recv_timeout(Duration::from_secs(2)).expect("close() hung during blocked write");
    let elapsed = start.elapsed();

    assert!(elapsed < Duration::from_secs(2), "close blocked for {elapsed:?}");
    let code = wait_for_exit(&session, Duration::from_secs(2));
    assert_ne!(code, 0, "child should have died from SIGHUP");
    let write_res = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("blocked write did not unblock after close()");
    assert!(matches!(write_res, Err(PtyError::Closed)), "expected Closed, got {write_res:?}");
}

#[test]
fn t11_write_returns_closed_when_slave_hangs_up() {
    // Case 1: child exits while a large write is blocked waiting to drain.
    let dir = tempfile::tempdir().unwrap();
    let (out, on_data) = new_output_buffer();
    let session = Arc::new(
        PtySession::spawn(
            &cmd_in(&dir, "sh", &["-c", "stty raw -echo; printf R; sleep 0.3"]),
            PtySize { cols: 80, rows: 24 },
            on_data,
        )
        .unwrap(),
    );

    wait_for_output(&out, Duration::from_secs(5), |b| b.contains(&b'R'));

    let (tx, rx) = std::sync::mpsc::channel();
    let writer_session = Arc::clone(&session);
    let handle = std::thread::spawn(move || {
        let res = writer_session.write(&vec![b'a'; 65536]);
        let _ = tx.send(res);
    });

    let write_res = match rx.recv_timeout(Duration::from_secs(2)) {
        Ok(res) => res,
        Err(err) => {
            session.close();
            let _ = handle.join();
            panic!("write did not return after child exited: {err}");
        }
    };
    let _ = handle.join();
    assert!(
        matches!(write_res, Err(PtyError::Closed)),
        "expected Closed after child exited during write, got {write_res:?}"
    );
    assert_eq!(wait_for_exit(&session, Duration::from_secs(2)), 0);

    // Case 2: large write started after the child has already exited and closed the slave.
    let (tx2, rx2) = std::sync::mpsc::channel();
    let writer_session2 = Arc::clone(&session);
    let handle2 = std::thread::spawn(move || {
        let res = writer_session2.write(&vec![b'b'; 65536]);
        let _ = tx2.send(res);
    });
    let write_res2 = match rx2.recv_timeout(Duration::from_secs(2)) {
        Ok(res) => res,
        Err(err) => {
            session.close();
            let _ = handle2.join();
            panic!("write started after child exit did not return: {err}");
        }
    };
    let _ = handle2.join();
    assert!(
        matches!(write_res2, Err(PtyError::Closed)),
        "expected Closed when writing after child exited, got {write_res2:?}"
    );
}
