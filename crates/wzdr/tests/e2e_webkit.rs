//! Test 9d, played by `make e2e` on the release binary where WebKitGTK is: a card created while the
//! board is open in a real WebKit view is on the page within seconds — the first event of the
//! stream, cards one at a time, then a burst. WebKit 2.52 holds the end of an event until the next
//! bytes of the stream arrive: without the comments that trail each event, a card created alone
//! comes with the keep-alive, 15 s later.
//!
//! Each card is waited for before the next is created: any event makes the page read the cards
//! again, so a card created while the previous one is still held would come with it and hide the
//! delay.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(target_os = "linux")]

mod support;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use support::{Rig, say};
use tempfile::TempDir;

const VIEW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/webkit_view.py");
const CARDS: u64 = 10;
/// Past the last trailing comment (2.5 s) with margin for machine load, far under the keep-alive (15 s).
const ON_THE_PAGE_WITHIN: u64 = 10_000;
const DARK_BG: &str = "rgb(17, 19, 23)";
const LIGHT_BG: &str = "rgb(246, 247, 249)";

struct WebKitView {
    child: Child,
    _runtime: TempDir,
    lines: Receiver<String>,
    webkit: String,
}

impl WebKitView {
    fn open(rig: &Rig) -> Option<Self> {
        // The display's sockets: a private folder with a short name, whatever the build folder's is
        // (the name of a socket is 107 bytes at most).
        let runtime = tempfile::Builder::new().prefix("wzdr-").tempdir().unwrap();
        let mut child = Command::new("python3")
            .args([VIEW, &format!("{}/board#token={}", rig.url(), rig.token()), "120"])
            .env_clear()
            .env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("HOME", rig.root.join("user"))
            .env("LANG", "C.UTF-8")
            .env("XDG_RUNTIME_DIR", runtime.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (tx, lines) = mpsc::channel::<String>();
        let out = BufReader::new(child.stdout.take().unwrap());
        std::thread::spawn(move || {
            out.lines().map_while(Result::ok).all(|line| tx.send(line).is_ok())
        });

        let mut webkit = String::new();
        loop {
            match lines.recv_timeout(Duration::from_millis(60_000)).ok().as_deref() {
                Some("stream") => break,
                Some(missing) if missing.starts_with("missing ") => {
                    say(&format!("::note e2e webkit: skipped, {missing}"));
                    child.wait().unwrap();
                    return None;
                }
                Some(failed) if failed.starts_with("failed ") => {
                    panic!("the WebKit view {failed}")
                }
                Some(version) if version.starts_with("webkit ") => webkit = version.to_owned(),
                Some(_) => {}
                None => panic!("the WebKit view did not open the stream"),
            }
        }
        Some(Self { child, _runtime: runtime, lines, webkit })
    }

    fn line(&self, within_ms: u64) -> Option<String> {
        self.lines.recv_timeout(Duration::from_millis(within_ms)).ok()
    }

    fn close(mut self) {
        drop(self.child.stdin.take());
        self.child.wait().unwrap();
    }
}

fn create(rig: &Rig, index: u64) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
    rig.run(&["card", "create", &format!("wk-{index}-{now}")]).ok();
}

#[test]
#[ignore = "the release binary: `make e2e`"]
fn t09d_a_created_card_is_on_a_webkit_page_within_seconds() {
    let rig = Rig::with_project();
    let Some(view) = WebKitView::open(&rig) else { return };

    let mut seen = BTreeMap::new();
    let mut on_the_page = |last: u64| {
        let deadline = Instant::now() + Duration::from_millis(ON_THE_PAGE_WITHIN);
        while !seen.contains_key(&last) {
            let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u64;
            let text = view.line(left).unwrap_or_else(|| {
                panic!(
                    "card {last} is not on the page after {ON_THE_PAGE_WITHIN} ms; seen: {seen:?}"
                )
            });
            if let ["seen", index, delay] = text.split(' ').collect::<Vec<_>>()[..] {
                seen.insert(index.parse::<u64>().unwrap(), delay.parse::<u64>().unwrap());
            }
        }
    };

    // Five cards one at a time — the first is the first event of the stream — then five in a burst.
    for index in 1..=CARDS / 2 {
        create(&rig, index);
        on_the_page(index);
    }
    for index in CARDS / 2 + 1..=CARDS {
        create(&rig, index);
    }
    for index in CARDS / 2 + 1..=CARDS {
        on_the_page(index);
    }
    let webkit = view.webkit.clone();
    view.close();

    let delays: Vec<u64> = seen.values().copied().collect();
    say(&format!(
        "::note e2e webkit: {} cards on a {webkit} page after {delays:?} ms",
        delays.len()
    ));
    assert_eq!(delays.len() as u64, CARDS, "the cards that came on the page: {seen:?}");
    assert!(
        delays.iter().all(|delay| *delay < ON_THE_PAGE_WITHIN),
        "a card took {ON_THE_PAGE_WITHIN} ms or more to come on the page: {delays:?}"
    );
}

#[test]
#[ignore = "the release binary: `make e2e`"]
fn t40_the_theme_in_webkit_follows_the_setting() {
    let rig = Rig::with_project();
    // Start from `light`, so setting `dark` below always flips `data-theme` whatever the hour.
    rig.run(&["setting", "set", "ui.theme", "light"]).ok();
    let Some(view) = WebKitView::open(&rig) else { return };

    let wait_theme = |expected_mode: &str, expected_bg: &str| {
        let prefix = format!("theme {expected_mode} ");
        let deadline = Instant::now() + Duration::from_millis(ON_THE_PAGE_WITHIN);
        let mut seen = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u64;
            let line = view.line(left).unwrap_or_else(|| {
                panic!(
                    "theme {expected_mode} did not apply within {ON_THE_PAGE_WITHIN} ms; \
                     seen: {seen:?}"
                )
            });
            if let Some(bg) = line.strip_prefix(&prefix) {
                assert_eq!(bg, expected_bg, "background under {expected_mode}: {line}");
                return;
            }
            seen.push(line);
        }
    };

    rig.run(&["setting", "set", "ui.theme", "dark"]).ok();
    wait_theme("dark", DARK_BG);

    rig.run(&["setting", "set", "ui.theme", "light"]).ok();
    wait_theme("light", LIGHT_BG);

    view.close();
}
