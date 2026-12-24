//! A session told in steps, whatever its harness.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::transcript::{
    Action, Answered, Doing, Entry, MAX_ENTRIES, MAX_OUTPUT, Places, Purpose, Reader, Step, doing,
};

fn says(text: &str, more: bool) -> Step {
    Step::Says { text: text.to_owned(), more }
}

fn does(id: &str, action: Action) -> Step {
    Step::Does { id: id.to_owned(), action }
}

fn answers(id: &str, output: &str, ok: bool) -> Step {
    Step::Answers { id: id.to_owned(), output: output.to_owned(), ok }
}

fn places() -> Places {
    Places {
        roots: vec!["/work/repo/.worktrees/card-1".into(), "/work/home/runs/7".into()],
        check: Some("./verify.sh".into()),
    }
}

#[test]
fn an_answer_goes_to_its_call_and_words_that_go_on_are_one_text() {
    let mut reader = Reader::new(places());
    reader.step(says("I read ", false));
    reader.step(says("the cart.", true));
    reader
        .step(does("a", Action::Reads { path: "/work/repo/.worktrees/card-1/src/cart.py".into() }));
    reader.step(does("b", Action::Edits { path: "/work/repo/.worktrees/card-1/cart.py".into() }));
    reader.step(answers("b", "done", true));
    reader.step(answers("a", "\u{1b}[31mno such file\u{1b}[0m\r\n", false));
    reader.step(answers("never", "asked", true));
    reader.step(does("c", Action::Edits { path: "/work/repo/.worktrees/card-1/cart.py".into() }));
    reader.step(says("Done.", false));
    reader.turn();
    let told = reader.finish();
    let did = |action, answered, output: &str| Entry::Did {
        action,
        answered,
        output: output.into(),
        cut: 0,
    };
    assert_eq!(
        told.entries,
        [
            Entry::Said { text: "I read the cart.".into() },
            did(Action::Reads { path: "src/cart.py".into() }, Answered::Failed, "no such file"),
            did(Action::Edits { path: "cart.py".into() }, Answered::Ok, "done"),
            did(Action::Edits { path: "cart.py".into() }, Answered::NotYet, ""),
            Entry::Said { text: "Done.".into() },
        ]
    );
    assert_eq!((told.touched, told.earlier), (vec!["cart.py".to_owned()], 0));
}

#[test]
fn a_turn_is_told_between_two_and_printed_lines_are_one_block() {
    let mut reader = Reader::new(Places::default());
    reader.printed("");
    reader.printed("Traceback:");
    reader.printed("  line 2");
    reader.turn();
    reader.turn();
    reader.step(says("Again.", false));
    reader.trouble("HTTP 500");
    reader.turn();
    assert_eq!(
        reader.finish().entries,
        [
            Entry::Printed { text: "Traceback:\n  line 2".into(), cut: 0 },
            Entry::Turn,
            Entry::Said { text: "Again.".into() },
            Entry::Trouble { text: "HTTP 500".into() },
        ]
    );
}

#[test]
fn a_long_session_is_told_by_its_end_and_a_long_output_by_its_two_ends() {
    let mut reader = Reader::new(Places::default());
    for n in 0..MAX_ENTRIES + 5 {
        reader.step(does(&n.to_string(), Action::Uses { tool: n.to_string() }));
    }
    let long = format!("first\n{}\nlast é", "x".repeat(3 * MAX_OUTPUT));
    reader.step(answers(&(MAX_ENTRIES + 4).to_string(), &long, true));
    let told = reader.finish();
    assert_eq!((told.entries.len(), told.earlier), (MAX_ENTRIES, 5));
    let Some(Entry::Did { output, cut, .. }) = told.entries.last() else { panic!() };
    assert!(output.starts_with("first\n") && output.ends_with("last é"));
    assert_eq!(long.chars().count() - *cut as usize, MAX_OUTPUT);
}

#[test]
fn a_command_says_what_it_is_for() {
    let purpose = |command: &str| match Action::runs(command, None).told(&places()) {
        Action::Runs { purpose, .. } => purpose,
        other => panic!("{other:?}"),
    };
    for tests in [
        "cargo test --workspace",
        "cd app && npm --prefix app test",
        "python3 test_cart.py 2>&1 | tail -4 && git add cart.py && git commit -qm x",
        "RUST_LOG=debug timeout 60 cargo nextest run",
        "python3 -m pytest -q",
        "npx playwright test",
        "make check",
        "bash ./verify.sh --all",
        "/usr/bin/pytest",
    ] {
        assert_eq!(purpose(tests), Some(Purpose::Tests), "{tests}");
    }
    for commits in
        ["git add -A && git commit -m 'run cargo test first'", "git commit -q; wzdr why 3"]
    {
        assert_eq!(purpose(commits), Some(Purpose::Commits), "{commits}");
    }
    for board in ["wzdr card comment 3 - <<'EOF'\ncargo test\nEOF", "/opt/wzdr/bin/wzdr why 3"] {
        assert_eq!(purpose(board), Some(Purpose::Board), "{board}");
    }
    for nothing in [
        "git status; wzdr card show 3",
        "ls -la tests",
        "cat test_cart.py",
        "git status",
        "echo cargo test",
        "",
        "make",
    ] {
        assert_eq!(purpose(nothing), None, "{nothing}");
    }
}

#[test]
fn a_walk_to_where_the_session_is_is_left_out() {
    let told = |command: &str| match Action::runs(command, None).told(&places()) {
        Action::Runs { command, .. } => command,
        other => panic!("{other:?}"),
    };
    assert_eq!(told("cd /work/repo/.worktrees/card-1 && make"), "make");
    assert_eq!(told("cd /work/repo/.worktrees/card-1/app && make"), "cd app && make");
    for same in ["cd /work/repo/.worktrees/card-12 && make", "cd /tmp && make", "make"] {
        assert_eq!(told(same), same);
    }
}

#[test]
fn the_live_line_is_one_line() {
    let call = does("a", Action::runs("wzdr card comment 3 - <<'EOF'\nlong\nEOF", Some("Report")));
    assert_eq!(
        doing(&call, &places()),
        Doing::Does {
            action: Action::Runs {
                command: "wzdr card comment 3 - <<'EOF'".into(),
                about: Some("Report".into()),
                purpose: Some(Purpose::Board),
            }
        }
    );
    assert_eq!(doing(&says("x", false), &places()), Doing::Writes);
    assert_eq!(doing(&answers("a", "x", true), &places()), Doing::Thinks);
}
