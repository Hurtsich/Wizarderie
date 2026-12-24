//! A session each harness really played (its paths, ids and signatures replaced), told to somebody who
//! knows no format: `recorded.txt`, beside each `recorded.jsonl`, is what the page draws.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use wzdr_core::transcript::{Action, Answered, Entry, Places, Purpose, Reader, Transcript};
use wzdr_harness::agy::Agy;
use wzdr_harness::claude::ClaudeCode;
use wzdr_harness::hermes::Hermes;
use wzdr_harness::{Harness, ParseState, SessionEvent};

fn fixture(harness: &str, file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(harness).join(file)
}

fn read(adapter: &dyn Harness, log: &str, places: Places) -> Transcript {
    let mut reader = Reader::new(places);
    let mut state = ParseState::new();
    for line in log.lines() {
        let events = adapter.parse(line, &mut state);
        if events.is_empty() && !line.starts_with('{') && !adapter.chatter(line) {
            reader.printed(line);
        }
        for event in events {
            match event {
                SessionEvent::Step(step) => reader.step(step),
                SessionEvent::TurnEnded { .. } => reader.turn(),
                _ => {}
            }
        }
    }
    reader.finish()
}

fn told(transcript: &Transcript) -> String {
    let mut out = String::new();
    for entry in &transcript.entries {
        match entry {
            Entry::Said { text } => writeln!(out, "SAYS {text}").unwrap(),
            Entry::Printed { text, .. } => writeln!(out, "PRINTED {text}").unwrap(),
            Entry::Trouble { text } => writeln!(out, "TROUBLE {text}").unwrap(),
            Entry::Turn => writeln!(out, "--- another turn").unwrap(),
            Entry::Did { action, answered, output, cut } => {
                let what = match action {
                    Action::Runs { command, about, purpose } => {
                        let label = match purpose {
                            Some(Purpose::Tests) => "RUNS THE TESTS",
                            Some(Purpose::Commits) => "COMMITS",
                            Some(Purpose::Board) => "SPEAKS TO THE BOARD",
                            None => "RUNS",
                        };
                        let about = about.as_deref().map(|a| format!(" ({a})")).unwrap_or_default();
                        format!("{label}{about} {command}")
                    }
                    Action::Reads { path } => format!("READS {path}"),
                    Action::Edits { path } => format!("EDITS {path}"),
                    Action::Searches { pattern } => format!("SEARCHES {pattern}"),
                    Action::Browses { what } => format!("BROWSES {what}"),
                    Action::Uses { tool } => format!("USES {tool}"),
                };
                let how = match answered {
                    Answered::NotYet => "no answer",
                    Answered::Ok => "ok",
                    Answered::Failed => "failed",
                };
                writeln!(out, "{what}").unwrap();
                writeln!(out, "  = {how}, {} left out", cut).unwrap();
                for line in output.lines() {
                    writeln!(out, "  | {}", line.trim_end()).unwrap();
                }
            }
        }
    }
    writeln!(out, "TOUCHED {}", transcript.touched.join(", ")).unwrap();
    out
}

#[test]
fn each_harnesss_real_session_reads_as_a_thread() {
    let adapters: [(&str, &dyn Harness); 3] =
        [("claude", &ClaudeCode), ("hermes", &Hermes), ("agy", &Agy)];
    let mut wrong = Vec::new();
    for (name, adapter) in adapters {
        let log = fs::read_to_string(fixture(name, "recorded.jsonl")).unwrap();
        let places = Places {
            roots: [
                "/work/demo/.worktrees/card-2",
                "/work/demo/.worktrees/card-26",
                "/work/home/runs/15",
            ]
            .map(str::to_owned)
            .to_vec(),
            check: None,
        };
        let thread = told(&read(adapter, &log, places));
        // Set by hand to write the files again, then read them: they are the expectation.
        if std::env::var_os("WZDR_WRITE_RECORDED").is_some() {
            fs::write(fixture(name, "recorded.txt"), &thread).unwrap();
        }
        let expected = fs::read_to_string(fixture(name, "recorded.txt")).unwrap_or_default();
        if thread != expected {
            wrong.push(name);
        }
        // Nothing of a harness's own envelope is left in what is told.
        for mark in
            ["\"tool_use", "\"tool_result", "step_update", "_id\":\"", "exit_code", "\u{1b}"]
        {
            assert!(!thread.contains(mark), "{name}: {mark}");
        }
    }
    assert!(wrong.is_empty(), "not what was read: {wrong:?}");
}
