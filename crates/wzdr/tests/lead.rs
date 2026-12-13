//! The lead's watch (tests 10 and 11).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::process::Command;

use serde_json::Value;
use support::{Ran, Rig, wait};

fn as_lead(rig: &Rig, args: &[&str]) -> Command {
    let mut command = rig.command(args);
    command.env("WZDR_TOKEN", rig.lead_token());
    command
}

fn hook(rig: &Rig, input: &str) -> Ran {
    rig.feed(as_lead(rig, &["lead", "hook", "stop"]), input)
}

/// The user answers the lead's question: one thing the lead has to know, its own act being none.
fn news(rig: &Rig) {
    let card = rig.run(&["--json", "card", "create", "one"]).json()["id"].to_string();
    let args = ["--json", "request", "ask", &card, "well?", "--kind", "validation"];
    let request = rig.run_as(&rig.lead_token(), &args).json()["id"].to_string();
    rig.run(&["request", "answer", &request, "--choice", "approved", "-m", "yes"]).ok();
}

fn pending(rig: &Rig) -> usize {
    let inbox = rig.run_as(&rig.lead_token(), &["--json", "inbox"]).json();
    inbox["notices"].as_array().unwrap().len()
}

fn armed(rig: &Rig) -> bool {
    rig.get("/api/dispatcher")["lead"]["armed"] == true
}

fn block(ran: Ran) -> String {
    let printed = ran.ok();
    assert_eq!(printed.lines().count(), 1, "{printed}");
    let decision: Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(decision["decision"], "block");
    decision["reason"].as_str().unwrap().to_owned()
}

#[test]
fn t10_wait_prints_a_notice_written_after_it_started_and_acknowledges_it() {
    let rig = Rig::with_project();
    let watch = as_lead(&rig, &["wait", "--timeout", "60"]).spawn().unwrap();
    wait("the watch", || armed(&rig).then_some(()));
    news(&rig);
    let told: Ran = watch.wait_with_output().unwrap().into();
    let digest = told.ok();
    assert!(digest.contains("the user answered request 1"), "{digest}");
    assert_eq!(pending(&rig), 0);
    assert!(rig.run_as(&rig.lead_token(), &["inbox"]).ok().contains("Nothing"));
}

#[test]
fn t11_the_stop_hook_hands_over_arms_the_watch_or_says_nothing() {
    let rig = Rig::with_project();

    // Nothing pending and nobody watching: start the watch.
    let reason = block(hook(&rig, r#"{"session_id":"s-1"}"#));
    assert!(reason.contains("`wzdr wait`"), "{reason}");
    // The session was reported, which is what lets the application resume it.
    assert_eq!(rig.get("/api/dispatcher")["lead"]["present"], true);

    // Already going on because of the hook: nothing, even with news.
    news(&rig);
    let looped = hook(&rig, r#"{"session_id":"s-1","stop_hook_active":true}"#);
    assert_eq!((looped.code, looped.out.as_str()), (0, ""), "{}", looped.err);
    assert_eq!(pending(&rig), 1);

    // A pending notice: handed over, and acknowledged.
    let reason = block(hook(&rig, "{}"));
    assert!(reason.contains("the user answered request 1"), "{reason}");
    assert_eq!(pending(&rig), 0);

    // A watch is connected: nothing.
    let mut watch = as_lead(&rig, &["wait", "--timeout", "60"]).spawn().unwrap();
    wait("the watch", || armed(&rig).then_some(()));
    let quiet = hook(&rig, "{}");
    assert_eq!((quiet.code, quiet.out.as_str()), (0, ""), "{}", quiet.err);
    watch.kill().unwrap();
    watch.wait().unwrap();

    // Whatever goes wrong: the session stops.
    let garbled = hook(&rig, "not JSON");
    assert_eq!((garbled.code, garbled.out.as_str(), garbled.err.as_str()), (0, "", ""));
    let nobody = Rig::bare();
    let alone = nobody.feed(nobody.command(&["lead", "hook", "stop"]), "{}");
    assert_eq!((alone.code, alone.out.as_str(), alone.err.as_str()), (0, "", ""));
}

/// The digest a lead gets when it comes back is the stop hook's: it ends with the reminders like the
/// two others (plan of I2, §7.2: « every digest the lead receives »; found by its closing, S12).
#[test]
fn the_stop_hook_s_digest_ends_with_the_answers_still_to_apply() {
    let rig = Rig::with_project();
    news(&rig);
    let reason = block(hook(&rig, "{}"));
    assert!(reason.contains("the user answered request 1"), "{reason}");
    let last = reason.lines().last().unwrap();
    assert!(last.contains("request 1 (card 1) was answered and is not applied yet"), "{reason}");
    // Handed over, and acknowledged: with no digest to ride on, the reminder wakes nobody.
    assert_eq!(pending(&rig), 0);
    let next = block(hook(&rig, "{}"));
    assert!(next.contains("`wzdr wait`") && !next.contains("not applied yet"), "{next}");
    // The next digest carries it again, until somebody says what was done.
    rig.run(&["card", "comment", "1", "@lead and the answer?"]).ok();
    let again = block(hook(&rig, "{}"));
    assert!(again.contains("names you") && again.contains("not applied yet"), "{again}");
    rig.run_as(&rig.lead_token(), &["request", "applied", "1", "-m", "done"]).ok();
    rig.run(&["card", "comment", "1", "@lead thank you"]).ok();
    let after = block(hook(&rig, "{}"));
    assert!(after.contains("names you") && !after.contains("not applied yet"), "{after}");
}

#[test]
fn t17_the_inbox_ends_with_the_answers_still_to_apply() {
    let rig = Rig::with_project();
    news(&rig);
    let told = rig.run_as(&rig.lead_token(), &["inbox"]).ok();
    let last = told.lines().last().unwrap();
    assert!(last.contains("request 1 (card 1) was answered and is not applied yet"), "{told}");
    assert!(last.contains("wzdr request applied 1"), "{told}");
    // After the digest, not before it.
    assert!(
        told.find("the user answered request 1").unwrap() < told.find("not applied yet").unwrap()
    );
    // Told once is not told again, but the reminder stays until it is applied: it rides on a digest.
    rig.run_as(&rig.lead_token(), &["inbox", "--ack"]).ok();
    let quiet = rig.run_as(&rig.lead_token(), &["inbox"]).ok();
    assert!(quiet.contains("Nothing"), "{quiet}");
    assert_eq!(rig.get("/api/lead/inbox")["unapplied"][0]["id"], 1);
    rig.run_as(&rig.lead_token(), &["request", "applied", "1", "-m", "done"]).ok();
    assert_eq!(rig.get("/api/lead/inbox")["unapplied"], serde_json::json!([]));
}
