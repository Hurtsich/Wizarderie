#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `wzdr hook steer`, the hidden command a harness's plug-in runs (plan §10.2, tests 13, 14, 16).

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;
use wzdr_harness::steer::{HEADER, append};

const WZDR: &str = env!("CARGO_BIN_EXE_wzdr");

/// Runs `wzdr hook steer --format <format>`, `input` on its input and `inbox` as the variable.
fn hook(format: &str, input: &str, inbox: Option<&Path>) -> (i32, String) {
    let mut command = Command::new(WZDR);
    command.args(["hook", "steer", "--format", format]).env_remove("WZDR_INBOX");
    if let Some(inbox) = inbox {
        command.env("WZDR_INBOX", inbox);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap())
}

fn inbox_with(messages: &[&str]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("steer")).unwrap();
    let path = dir.path().join("steer/inbox");
    for message in messages {
        append(&path, message).unwrap();
    }
    (dir, path)
}

const ROOT: &str = r#"{"conversationId":"c-1"}"#;

#[test]
fn t13_the_agy_format_injects_the_block_and_prints_nothing_otherwise() {
    let (_dir, inbox) = inbox_with(&["first", "second"]);
    let (code, out) = hook("agy", ROOT, Some(&inbox));
    assert_eq!(code, 0);
    let printed: Value = serde_json::from_str(&out).unwrap();
    let message = printed["injectSteps"][0]["userMessage"].as_str().unwrap();
    assert_eq!(message, format!("{HEADER}\nfirst\n\nsecond"));
    assert_eq!(printed["injectSteps"].as_array().unwrap().len(), 1);
    // Taken: the next call has nothing.
    assert_eq!(hook("agy", ROOT, Some(&inbox)), (0, "{}\n".to_owned()));

    // A sub-agent's call leaves the messages to the root's.
    append(&inbox, "kept").unwrap();
    for payload in [r#"{"conversationId":"c-2","rootConversationId":"c-1"}"#] {
        assert_eq!(hook("agy", payload, Some(&inbox)), (0, "{}\n".to_owned()), "{payload}");
    }
    assert_eq!(std::fs::read_to_string(&inbox).unwrap().lines().count(), 1, "the inbox was taken");

    // A call that names no root, or an empty one, is the root's and takes the message.
    let (_dir2, other) = inbox_with(&["mine"]);
    for payload in
        [r#"{"conversationId":"c-1"}"#, r#"{"conversationId":"c-1","rootConversationId":""}"#]
    {
        assert_ne!(hook("agy", payload, Some(&other)).1, "{}\n", "{payload}");
        append(&other, "mine").unwrap();
    }

    // No variable, and an input that is no JSON object: nothing, and the inbox stays.
    assert_eq!(hook("agy", ROOT, None), (0, "{}\n".to_owned()));
    for payload in ["not json", "", "[1]", "null"] {
        assert_eq!(hook("agy", payload, Some(&inbox)), (0, "{}\n".to_owned()), "{payload:?}");
    }
    assert_eq!(std::fs::read_to_string(&inbox).unwrap().lines().count(), 1, "the inbox was taken");
    // A variable that names nothing there.
    let absent = inbox.with_file_name("nothing");
    assert_eq!(hook("agy", ROOT, Some(&absent)), (0, "{}\n".to_owned()));
}

#[test]
fn t14_the_text_format_prints_the_block_and_nothing_for_an_empty_inbox() {
    let (_dir, inbox) = inbox_with(&["look here", "and here"]);
    assert_eq!(hook("text", "", Some(&inbox)), (0, format!("{HEADER}\nlook here\n\nand here\n")));
    assert_eq!(hook("text", "", Some(&inbox)), (0, String::new()));
    assert_eq!(hook("text", "", None), (0, String::new()));
}

#[test]
fn t16_the_command_is_hidden_and_has_a_help() {
    let help = Command::new(WZDR).arg("--help").output().unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(help.contains("serve"), "{help}");
    for hidden in ["hook", "fake-agent"] {
        assert!(
            !help.lines().any(|line| line.trim_start().starts_with(hidden)),
            "{hidden}: {help}"
        );
    }
    let steer = Command::new(WZDR).args(["hook", "steer", "--help"]).output().unwrap();
    assert_eq!(steer.status.code(), Some(0));
}
