//! The lead's watch (tests 10 and 11).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;
use wzdr_core::config::CONFIG_VERSION;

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

fn hook_of(rig: &Rig, args: &[&str], input: &str) -> Ran {
    rig.feed(as_lead(rig, args), input)
}

/// What the lead's session was last said to be: the journal's `lead.session`, newest last.
fn session_of(rig: &Rig) -> Option<String> {
    let events = rig.get("/api/events?limit=1000");
    let found = events.as_array().unwrap().iter().rfind(|e| e["kind"] == "lead.session");
    found.map(|e| e["data"]["session"].as_str().unwrap().to_owned())
}

fn said(ran: Ran) -> Value {
    let printed = ran.ok();
    assert_eq!(printed.lines().count(), 1, "{printed}");
    serde_json::from_str(&printed).unwrap()
}

#[test]
fn t19_the_stop_hook_speaks_agy() {
    let rig = Rig::with_project();
    let stop = ["lead", "hook", "stop", "--format", "agy"];

    // Nothing pending and nobody watching: continue, with the order to arm the watch.
    let answer = said(hook_of(&rig, &stop, r#"{"conversationId":"c-1"}"#));
    assert_eq!(answer["decision"], "continue");
    assert!(answer["reason"].as_str().unwrap().contains("`wzdr wait`"), "{answer}");
    // The payload's conversation is the lead's session; Claude Code's field is not read here.
    assert_eq!(session_of(&rig).as_deref(), Some("c-1"));
    hook_of(&rig, &stop, r#"{"session_id":"not-this"}"#).ok();
    assert_eq!(session_of(&rig).as_deref(), Some("c-1"));

    // A notice: the digest, then the line of the answer still to apply.
    news(&rig);
    let answer = said(hook_of(&rig, &stop, "{}"));
    assert_eq!(answer["decision"], "continue");
    let reason = answer["reason"].as_str().unwrap();
    assert!(reason.contains("the user answered request 1"), "{reason}");
    let last = reason.lines().last().unwrap();
    assert!(last.contains("request 1 (card 1) was answered and is not applied yet"), "{reason}");
    assert_eq!(pending(&rig), 0);

    // Nothing pending and the watch armed: `{}`.
    let mut watch = as_lead(&rig, &["wait", "--timeout", "60"]).spawn().unwrap();
    wait("the watch", || armed(&rig).then_some(()));
    assert_eq!(hook_of(&rig, &stop, "{}").ok().trim(), "{}");
    watch.kill().unwrap();
    watch.wait().unwrap();

    // The default is Claude Code's, unchanged: the explicit flag prints the same.
    let claude = block(hook(&rig, "{}"));
    assert!(claude.contains("`wzdr wait`"), "{claude}");
    let explicit = hook_of(&rig, &["lead", "hook", "stop", "--format", "claude"], "{}");
    assert_eq!(said(explicit)["decision"], "block");

    // Whatever goes wrong: exit 0 and `{}`.
    let garbled = hook_of(&rig, &stop, "not JSON");
    assert_eq!((garbled.code, garbled.out.trim(), garbled.err.as_str()), (0, "{}", ""));
    let nobody = Rig::bare();
    let alone = nobody.feed(nobody.command(&stop), "{}");
    assert_eq!((alone.code, alone.out.trim(), alone.err.as_str()), (0, "{}", ""));
}

#[test]
fn t19_the_turn_hook_speaks_hermes() {
    let rig = Rig::with_project();
    let turn = ["lead", "hook", "turn", "--format", "hermes"];

    // Nothing to say: no output, even when nobody watches.
    let quiet = hook_of(&rig, &turn, r#"{"session_id":"h-1"}"#);
    assert_eq!((quiet.code, quiet.out.as_str()), (0, ""), "{}", quiet.err);
    // The payload's session, when it holds one, is the lead's.
    assert_eq!(session_of(&rig).as_deref(), Some("h-1"));
    hook_of(&rig, &turn, "{}").ok();
    assert_eq!(
        session_of(&rig).as_deref(),
        Some("h-1"),
        "no session in the payload: nothing recorded"
    );

    news(&rig);
    let answer = said(hook_of(&rig, &turn, "{}"));
    let context = answer["context"].as_str().unwrap();
    assert!(context.contains("the user answered request 1"), "{context}");
    assert!(context.lines().last().unwrap().contains("not applied yet"), "{context}");
    assert_eq!(pending(&rig), 0, "what was said is acknowledged");

    // Whatever goes wrong: exit 0 and no output.
    let garbled = hook_of(&rig, &turn, "not JSON");
    assert_eq!((garbled.code, garbled.out.as_str(), garbled.err.as_str()), (0, "", ""));
    let nobody = Rig::bare();
    let alone = nobody.feed(nobody.command(&turn), "{}");
    assert_eq!((alone.code, alone.out.as_str(), alone.err.as_str()), (0, "", ""));
    // The command wants its format.
    assert_eq!(rig.run(&["lead", "hook", "turn"]).code, 2);
}

/// The server's own answer for the lead's tab, as the user asks it.
fn launch(rig: &Rig) -> Value {
    rig.get("/api/lead/spec")
}

fn env_of(launch: &Value, name: &str) -> Option<String> {
    let pairs = launch["env"].as_array().unwrap();
    let found = pairs.iter().find(|pair| pair[0] == name);
    found.map(|pair| pair[1].as_str().unwrap().to_owned())
}

#[test]
fn t14_the_lead_s_tab_is_the_assistant_s_until_there_is_a_lead_and_a_project() {
    // No project: the assistant, in the user's home, with the board's address and the tool's home.
    let rig = Rig::new();
    let spec = launch(&rig);
    assert_eq!(spec["assistant"], true, "{spec}");
    assert_eq!(spec["args"], serde_json::json!(["setup"]));
    assert_eq!(spec["cwd"], rig.root.join("user").to_str().unwrap());
    assert!(spec["program"].as_str().unwrap().ends_with("wzdr"), "{spec}");
    assert_eq!(env_of(&spec, "WZDR_URL"), Some(rig.url()));
    assert_eq!(env_of(&spec, "WZDR_HOME"), Some(rig.home.display().to_string()));
    assert_eq!(env_of(&spec, "WZDR_TOKEN"), None, "the assistant is the user's: no token");
    assert_eq!(spec["resumed"], false);

    // A project, but a lead's harness that is not on this machine: still the assistant.
    rig.run(&["init"]).ok();
    assert_eq!(launch(&rig)["assistant"], true);
}

#[test]
fn t14_with_a_project_and_a_harness_the_lead_has_its_own_launch() {
    let mut rig = Rig::bare();
    std::fs::create_dir_all(&rig.home).unwrap();
    std::fs::write(
        rig.home.join("config.toml"),
        format!("config_version = {CONFIG_VERSION}\n\n[lead]\nharness = \"fake\"\n"),
    )
    .unwrap();
    rig.serve();
    // A harness, and no project yet: the assistant again.
    assert_eq!(launch(&rig)["assistant"], true);
    rig.run(&["init"]).ok();
    let spec = launch(&rig);
    assert_eq!(spec["assistant"], false, "{spec}");
    assert_ne!(spec["args"], serde_json::json!(["setup"]));
    assert_eq!(spec["cwd"], rig.repo.to_str().unwrap());
    assert_eq!(env_of(&spec, "WZDR_TOKEN"), Some(rig.lead_token()), "the lead's own token");
    assert_eq!(env_of(&spec, "WZDR_URL"), Some(rig.url()));
}

#[test]
fn t15_lead_start_runs_the_session_the_server_names_without_a_token_on_screen() {
    let mut rig = Rig::bare();
    std::fs::create_dir_all(&rig.home).unwrap();
    std::fs::write(
        rig.home.join("config.toml"),
        format!("config_version = {CONFIG_VERSION}\n\n[lead]\nharness = \"fake\"\n"),
    )
    .unwrap();
    rig.serve();
    rig.run(&["init"]).ok();
    // The fake harness runs `sh`: ours, first in the path, writes down what it was given.
    let shim = rig.root.join("shim");
    std::fs::create_dir_all(&shim).unwrap();
    let seen = rig.root.join("seen");
    let script = format!(
        "#!/bin/sh\n{{ echo \"pid=$$\"; echo \"cwd=$(pwd -P)\"; env; echo \"args=$*\"; }} > '{}'\n\
         echo harness-ran\n",
        seen.display()
    );
    std::fs::write(shim.join("sh"), script).unwrap();
    std::fs::set_permissions(shim.join("sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let elsewhere = rig.root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    // Run from a folder of nowhere, with a shell that already holds the user's token and a language.
    let mut command = rig.command(&["lead", "start"]);
    command
        .current_dir(&elsewhere)
        .env("PATH", format!("{}:{}", shim.display(), support::PATH))
        .env("WZDR_TOKEN", rig.token())
        .env("WZDR_LANG", "fr");
    let child = command.spawn().unwrap();
    let pid = child.id();
    let ran: Ran = child.wait_with_output().unwrap().into();
    assert_eq!(ran.code, 0, "{}\n{}", ran.out, ran.err);
    assert_eq!(ran.out.trim(), "harness-ran", "{}", ran.out);

    let seen = std::fs::read_to_string(&seen).unwrap();
    let line = |text: String| assert!(seen.lines().any(|l| l == text), "{text} not in {seen}");
    // The command became the harness: same process.
    line(format!("pid={pid}"));
    // The project's folder, the board's address, the lead's token and not the caller's.
    line(format!("cwd={}", rig.repo.canonicalize().unwrap().display()));
    line(format!("WZDR_URL={}", rig.url()));
    line(format!("WZDR_TOKEN={}", rig.lead_token()));
    assert!(!seen.contains("WZDR_LANG="), "{seen}");
    // The token is not on the argument list, where `ps` would read it.
    let args = &seen[seen.find("\nargs=").unwrap()..];
    assert!(args.contains("interactive lead session"), "{args}");
    assert!(!args.contains(&rig.lead_token()), "{args}");
    // Neither the screen nor an error says a token.
    assert!(!ran.out.contains(&rig.lead_token()), "{}", ran.out);
    assert!(!ran.err.contains(&rig.lead_token()), "{}", ran.err);

    // A harness that cannot be run is said without the environment it was to get.
    let mut command = rig.command(&["lead", "start"]);
    command.env("PATH", rig.root.join("nothing"));
    let missing: Ran = command.output().unwrap().into();
    assert_eq!(missing.code, 1, "{}", missing.err);
    assert!(!missing.err.contains(&rig.lead_token()), "{}", missing.err);
    assert!(!missing.err.contains(&rig.token()), "{}", missing.err);

    // A refused caller hears the refusal, and no token of theirs in it.
    let refused = rig.run_as("a-token-that-is-not", &["lead", "start"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(!refused.err.contains("a-token-that-is-not"), "{}", refused.err);
}
