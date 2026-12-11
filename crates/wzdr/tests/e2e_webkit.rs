//! Test 9d, played by `make e2e` on the release binary where WebKitGTK is: a card created while the
//! board is open in a real WebKit view is on the page within seconds, one at a time and in a burst.
//! WebKit 2.52 holds the end of an event until the next bytes of the stream arrive: without the
//! comments that trail each event, a card comes with the keep-alive, 15 s later.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(target_os = "linux")]

mod support;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use support::{Rig, say};

const VIEW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/webkit_view.py");
const CARDS: u64 = 10;
/// Past the last trailing comment (2.5 s), far under the keep-alive (15 s).
const ON_THE_PAGE_WITHIN: u64 = 4000;

fn create(rig: &Rig, index: u64) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
    rig.run(&["card", "create", &format!("wk-{index}-{now}")]).ok();
}

#[test]
#[ignore = "the release binary: `make e2e`"]
fn t09d_a_created_card_is_on_a_webkit_page_within_seconds() {
    let rig = Rig::with_project();
    let runtime = rig.root.join("runtime");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut view = Command::new("python3")
        .args([VIEW, &format!("{}/#token={}", rig.url(), rig.token()), "120"])
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("HOME", rig.root.join("user"))
        .env("LANG", "C.UTF-8")
        .env("XDG_RUNTIME_DIR", &runtime)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (tx, lines) = mpsc::channel::<String>();
    let out = BufReader::new(view.stdout.take().unwrap());
    std::thread::spawn(move || out.lines().map_while(Result::ok).all(|line| tx.send(line).is_ok()));
    let line = |within: u64| lines.recv_timeout(Duration::from_millis(within)).ok();

    // The page, loaded: its stream is the only way a new card reaches it from here on.
    let mut webkit = String::new();
    loop {
        match line(60_000).as_deref() {
            Some("ready") => break,
            Some(missing) if missing.starts_with("missing ") => {
                say(&format!("::note e2e webkit: skipped, {missing}"));
                view.wait().unwrap();
                return;
            }
            Some(version) if version.starts_with("webkit ") => webkit = version.to_owned(),
            Some(_) => {}
            None => panic!("the WebKit view did not load the page"),
        }
    }
    create(&rig, 0);
    let mut seen = BTreeMap::new();
    let read = |within: u64, seen: &mut BTreeMap<u64, u64>| {
        let Some(text) = line(within) else { return false };
        if let ["seen", index, delay] = text.split(' ').collect::<Vec<_>>()[..] {
            seen.insert(index.parse().unwrap(), delay.parse().unwrap());
        }
        true
    };
    while !seen.contains_key(&0) {
        assert!(read(30_000, &mut seen), "the first card never came on the page");
    }

    // Five cards one at a time, then five in a burst.
    for index in 1..=CARDS {
        create(&rig, index);
        if index <= CARDS / 2 {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while seen.len() <= CARDS as usize && Instant::now() < deadline {
        read(500, &mut seen);
    }
    drop(view.stdin.take());
    view.wait().unwrap();

    seen.remove(&0);
    let delays: Vec<u64> = seen.values().copied().collect();
    say(&format!(
        "::note e2e webkit: {} cards on a {webkit} page after {delays:?} ms",
        delays.len()
    ));
    assert_eq!(delays.len() as u64, CARDS, "cards that came on the page within 20 s: {seen:?}");
    assert!(
        delays.iter().all(|delay| *delay < ON_THE_PAGE_WITHIN),
        "a card took {ON_THE_PAGE_WITHIN} ms or more to come on the page: {delays:?}"
    );
}
