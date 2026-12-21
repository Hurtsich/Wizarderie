#![allow(clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
#[path = "../src/server.rs"]
pub mod server;

#[path = "../src/lead.rs"]
pub mod lead;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

use lead::{DataSink, LeadLaunchSpec, LeadManager, launch_env};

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

fn pair(name: &str, value: &str) -> (OsString, OsString) {
    (OsString::from(name), OsString::from(value))
}

fn texts(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(n, v)| ((*n).to_owned(), (*v).to_owned())).collect()
}

#[test]
fn t20_the_terminal_starts_in_the_users_environment_with_the_launch_over_it() {
    let inherited = vec![
        pair("PATH", "/usr/bin"),
        pair("HOME", "/srv/user"),
        pair("WZDR_TOKEN", "inherited"),
        pair("WZDR_LANG", "fr"),
    ];

    // A variable of the inherited environment is kept; the inherited token is gone.
    let env = launch_env(inherited.clone().into_iter(), &texts(&[("WZDR_URL", "http://x")]));
    assert!(env.contains(&("PATH".into(), "/usr/bin".into())), "{env:?}");
    assert!(env.contains(&("HOME".into(), "/srv/user".into())), "{env:?}");
    assert!(env.iter().all(|(name, _)| name != "WZDR_TOKEN"), "{env:?}");
    // The lead is an agent: the user's language does not reach its command line.
    assert!(env.iter().all(|(name, _)| name != "WZDR_LANG"), "{env:?}");
    assert_eq!(env.last(), Some(&("WZDR_URL".into(), "http://x".into())));

    // The launch wins on a name both have; its token is the one there is.
    let launch = texts(&[("PATH", "/launch"), ("WZDR_TOKEN", "launch")]);
    let env = launch_env(inherited.into_iter(), &launch);
    let paths: Vec<&str> =
        env.iter().filter(|(n, _)| n == "PATH").map(|(_, v)| v.as_str()).collect();
    assert_eq!(paths, ["/launch"]);
    let tokens: Vec<&str> =
        env.iter().filter(|(n, _)| n == "WZDR_TOKEN").map(|(_, v)| v.as_str()).collect();
    assert_eq!(tokens, ["launch"]);

    // What is not text is left out, name or value, and nothing panics: built from bytes, handed in.
    let not_text = || OsString::from_vec(vec![0x66, 0xff]);
    let inherited = vec![
        pair("KEPT", "yes"),
        (OsString::from("BAD_VALUE"), not_text()),
        (not_text(), OsString::from("bad name")),
    ];
    let env = launch_env(inherited.into_iter(), &[]);
    assert_eq!(env, texts(&[("KEPT", "yes")]));
}

#[test]
fn t20_the_terminal_s_command_sees_the_test_process_s_path_beside_the_launch() {
    let dir = tempfile::tempdir().unwrap();
    let cwd = dir.path().to_string_lossy().to_string();
    let mgr = LeadManager::new();
    let (sink, buf) = collect_sink();
    let spec = LeadLaunchSpec {
        program: "sh".to_owned(),
        args: vec![
            "-c".to_owned(),
            "printf 'SEEN:%s|%s\\n' \"$PATH\" \"$WZDR_PROBE\"; exec cat".to_owned(),
        ],
        env: texts(&[("WZDR_PROBE", "from-the-launch")]),
        cwd,
        resumed: false,
    };
    mgr.start_with(80, 24, sink, || Ok(spec)).unwrap();
    let own = std::env::var("PATH").unwrap();
    let seen = wait_for_bytes(&buf, &format!("SEEN:{own}|from-the-launch"));
    assert!(seen.contains("from-the-launch"));
    mgr.stop();
}
