//! The commands against the running server (tests 5–9 and 13).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{Recorder, Rig, sandbox};
use wzdr_core::model::{RunKind, Timestamp};
use wzdr_core::snapshot::Launch;
use wzdr_store::Store;

/// A card nothing is launched for: it waits in the backlog.
fn card(rig: &Rig, title: &str) -> i64 {
    rig.run(&["--json", "card", "create", title]).json()["id"].as_i64().unwrap()
}

#[test]
fn t5_each_end_has_its_exit_code() {
    let rig = Rig::with_project();
    let id = card(&rig, "first").to_string();

    // A rule says no.
    rig.run(&["card", "archive", &id]).ok();
    let refused = rig.run(&["card", "move", &id, "todo"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(refused.err.contains("archived"), "{}", refused.err);
    // With `--json`, the API's error object, on stderr alone.
    let refused = rig.run(&["--json", "card", "move", &id, "todo"]);
    assert_eq!((refused.code, refused.out.as_str()), (1, ""));
    let error: serde_json::Value = serde_json::from_str(&refused.err).unwrap();
    assert_eq!(error["error"]["status"], 409);
    assert_eq!(error["error"]["code"], "conflict");

    // A bad flag, a bad value, a missing one.
    for usage in [
        &["board", "--nope"][..],
        &["card", "move", &id, "nowhere"][..],
        &["setting", "get", "nothing"][..],
        &["card", "edit", &id][..],
    ] {
        assert_eq!(rig.run(usage).code, 2, "{usage:?}");
    }

    // Nothing to tell within the time asked.
    let timed_out = rig.run_as(&rig.lead_token(), &["wait", "--timeout", "1"]);
    assert_eq!((timed_out.code, timed_out.out.as_str()), (4, ""), "{}", timed_out.err);

    // No server.
    let nobody = Rig::bare();
    assert_eq!(nobody.run(&["board"]).code, 3);
    assert_eq!(nobody.run_as("t", &["--url", "http://127.0.0.1:1", "board"]).code, 3);
}

#[test]
fn t6_json_prints_the_body_and_a_human_gets_lines() {
    let rig = Rig::with_project();
    let id = card(&rig, "A card to read");
    rig.run(&["card", "comment", &id.to_string(), "a first word"]).ok();
    let body = rig.body(&format!("/api/cards/{id}"));

    let printed = rig.run(&["--json", "card", "show", &id.to_string()]).ok();
    assert_eq!(printed, format!("{body}\n"));

    let lines = rig.run(&["card", "show", &id.to_string()]).ok();
    assert!(serde_json::from_str::<serde_json::Value>(&lines).is_err(), "{lines}");
    // The card, its comments and why it does not move.
    let why = rig.get(&format!("/api/cards/{id}/why"));
    for part in ["A card to read", "[backlog]", "a first word", why["sentence"].as_str().unwrap()] {
        assert!(lines.contains(part), "`{part}` is not in:\n{lines}");
    }
}

#[test]
fn t7_each_command_is_the_request_of_its_route() {
    let rig = Rig::new();
    let proxy = Recorder::new(&rig);
    let (user, lead) = (rig.token(), rig.lead_token());

    /// The command, the token, its request, and the event of a mutation it makes.
    type Row<'a> = (&'a [&'a str], &'a str, &'a str, Option<&'a str>);
    let rows: &[Row] = &[
        (&["init"], &user, "POST /api/projects", Some("project.created")),
        (&["status"], &user, "GET /api/dispatcher", None),
        (&["status"], &user, "GET /api/health", None),
        (&["project", "list"], &user, "GET /api/projects", None),
        (&["project", "show", "repo"], &user, "GET /api/projects/repo", None),
        (
            &["project", "set", "repo", "--verify", "true"],
            &user,
            "PATCH /api/projects/repo",
            Some("project.updated"),
        ),
        (&["card", "create", "one"], &user, "POST /api/cards", Some("card.created")),
        (&["card", "create", "two"], &user, "POST /api/cards", Some("card.created")),
        (&["board"], &user, "GET /api/cards", None),
        (&["board", "--project", "repo"], &user, "GET /api/cards?project=repo", None),
        (&["card", "show", "1"], &user, "GET /api/cards/1", None),
        (&["card", "show", "1"], &user, "GET /api/cards/1/comments", None),
        (&["card", "show", "1"], &user, "GET /api/cards/1/why", None),
        (
            &["card", "edit", "1", "--title", "uno"],
            &user,
            "PATCH /api/cards/1",
            Some("card.updated"),
        ),
        (
            &["card", "comment", "1", "hello"],
            &user,
            "POST /api/cards/1/comments",
            Some("card.commented"),
        ),
        (&["card", "comments", "1"], &user, "GET /api/cards/1/comments", None),
        (&["why", "1"], &user, "GET /api/cards/1/why", None),
        (&["card", "take", "1"], &user, "POST /api/cards/1/take", Some("card.moved")),
        (&["card", "move", "1", "review"], &user, "POST /api/cards/1/move", Some("card.moved")),
        (
            &["card", "review", "1", "changes", "-m", "again"],
            &lead,
            "POST /api/cards/1/review",
            Some("card.reviewed"),
        ),
        (
            &["card", "freeze", "1", "-m", "wait for two", "--until-card", "2"],
            &user,
            "POST /api/cards/1/freeze",
            Some("card.frozen"),
        ),
        (&["card", "unfreeze", "1"], &user, "POST /api/cards/1/unfreeze", Some("card.unfrozen")),
        (&["card", "relaunch", "1"], &user, "POST /api/cards/1/relaunch", Some("card.relaunched")),
        (&["card", "propose", "an idea"], &user, "POST /api/cards", Some("card.created")),
        (
            &["card", "triage", "3", "accept"],
            &user,
            "POST /api/cards/3/proposal",
            Some("proposal.accepted"),
        ),
        (&["card", "archive", "2"], &user, "POST /api/cards/2/archive", Some("card.archived")),
        (
            &[
                "request", "ask", "1", "which?", "--kind", "decision", "--option", "a", "--option",
                "b",
            ],
            &user,
            "POST /api/cards/1/requests",
            Some("request.asked"),
        ),
        (
            &["request", "answer", "1", "--option", "1"],
            &user,
            "POST /api/requests/1/answer",
            Some("request.answered"),
        ),
        (
            &["request", "ask", "1", "try it", "--kind", "trial"],
            &user,
            "POST /api/cards/1/requests",
            Some("request.asked"),
        ),
        (
            &["request", "withdraw", "2"],
            &user,
            "POST /api/requests/2/withdraw",
            Some("request.withdrawn"),
        ),
        (&["request", "list"], &user, "GET /api/requests", None),
        (&["request", "list", "--open"], &user, "GET /api/requests?open=true", None),
        (&["runs"], &user, "GET /api/runs", None),
        (&["runs", "--active"], &user, "GET /api/runs?active=true", None),
        (&["role", "list"], &user, "GET /api/roles", None),
        (&["role", "show", "worker"], &user, "GET /api/roles", None),
        (
            &["role", "set", "builder", "--duty", "work", "--harness", "fake"],
            &user,
            "PUT /api/roles/builder",
            Some("role.saved"),
        ),
        (&["role", "disable", "builder"], &user, "PUT /api/roles/builder", Some("role.saved")),
        (&["role", "enable", "builder"], &user, "PUT /api/roles/builder", Some("role.saved")),
        (&["setting", "list"], &user, "GET /api/settings", None),
        (&["setting", "get", "delegation"], &user, "GET /api/settings", None),
        (
            &["setting", "set", "delegation", "off"],
            &user,
            "PUT /api/settings/delegation",
            Some("setting.changed"),
        ),
        (&["harness", "list"], &user, "GET /api/dispatcher", None),
        (&["inbox"], &lead, "GET /api/lead/inbox", None),
        (&["inbox", "--ack"], &lead, "POST /api/lead/inbox/ack", None),
        (&["wait", "--timeout", "0"], &lead, "GET /api/lead/wait?timeout=0", None),
    ];
    for (args, token, request, event) in rows {
        let before = rig.journal().len();
        let mut all = vec!["--url", proxy.url.as_str()];
        all.extend_from_slice(args);
        let ran = rig.run_as(token, &all);
        // `wait` ends 0 with something to tell, 4 without.
        let ended = if args[0] == "wait" { [0, 4].contains(&ran.code) } else { ran.code == 0 };
        assert!(ended, "{args:?} ended {}: {}", ran.code, ran.err);
        let seen = proxy.take();
        assert!(seen.iter().any(|s| s == request), "{args:?} sent {seen:?}, not {request}");
        let journal = rig.journal();
        match event {
            Some(kind) => assert!(
                journal[before..].iter().any(|k| k == kind),
                "{args:?} wrote {:?}, not {kind}",
                &journal[before..]
            ),
            None => assert_eq!(journal.len(), before, "{args:?} wrote an event"),
        }
    }

    // These need a run, or a harness that is suspended: the request is sent, and refused.
    for (args, request) in [
        (&["run", "show", "99"][..], "GET /api/runs/99"),
        (&["run", "log", "99", "--tail", "5"][..], "GET /api/runs/99/log?tail=5"),
        (&["run", "stop", "99"][..], "POST /api/runs/99/stop"),
        (&["run", "message", "99", "hi"][..], "POST /api/runs/99/messages"),
        (&["harness", "resume", "nobody"][..], "POST /api/harnesses/nobody/resume"),
    ] {
        let mut all = vec!["--url", proxy.url.as_str()];
        all.extend_from_slice(args);
        let ran = rig.run_as(&user, &all);
        assert_eq!(ran.code, 1, "{args:?}: {}", ran.err);
        assert_eq!(proxy.take(), [request], "{args:?}");
    }

    // The bodies say what was typed.
    let one = rig.card(1);
    assert_eq!(one["title"], "uno");
    let requests = rig.get("/api/requests");
    assert_eq!(requests[0]["options"], json!(["a", "b"]));
    assert_eq!(requests[0]["answer"]["options"], json!([1]));
}

#[test]
fn t7_a_request_needs_its_kind_and_a_decision_its_options() {
    let rig = Rig::with_project();
    let id = card(&rig, "one").to_string();
    let no_kind = rig.run(&["request", "ask", &id, "well?"]);
    assert_eq!(no_kind.code, 2);
    assert!(no_kind.err.contains("--kind"), "{}", no_kind.err);
    for options in [&["a"][..], &["a", "b", "c", "d", "e", "f"][..]] {
        let mut args = vec!["request", "ask", &id, "which?", "--kind", "decision"];
        for option in options {
            args.extend_from_slice(&["--option", option]);
        }
        let refused = rig.run(&args);
        assert_eq!(refused.code, 1, "{}", refused.err);
        assert!(refused.err.contains("2 to 5"), "{}", refused.err);
    }
    assert_eq!(rig.get("/api/requests"), json!([]));
}

#[test]
fn t8_the_variable_comes_before_the_file_and_a_run_edits_no_card() {
    let rig = Rig::with_project();
    let who = rig.run(&["--json", "card", "create", "by the file"]).json();
    assert_eq!(who["created_by"], "user");
    let lead = rig.run_as(&rig.lead_token(), &["--json", "card", "create", "by the lead"]).json();
    assert_eq!(lead["created_by"], "lead");
    assert_eq!(rig.run_as("not a token", &["board"]).code, 1);

    // A run's token, claimed beside the server: its harness is not installed, so the engine
    // launches nothing of its own for the card.
    let id = rig
        .run(&["--json", "card", "create", "t", "--assignee", "worker", "--status", "todo"])
        .json()["id"]
        .as_i64()
        .unwrap();
    let store = Store::open(&rig.home.join("wzdr.db"), &rig.home.join("backups"), now()).unwrap();
    let launch = Launch {
        card: id,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("claude-code".into()),
        entry_seq: store.card(id).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    let run = store.claim_run(&launch, now()).unwrap();

    let id = id.to_string();
    let edit = rig.run_as(&run.token, &["card", "edit", &id, "--title", "mine now"]);
    assert_eq!(edit.code, 1, "{}", edit.err);
    assert_eq!(rig.card(id.parse().unwrap())["title"], "t");
    // What it may do goes through, under its own name.
    let said = rig.run_as(&run.token, &["--json", "card", "comment", &id, "here"]).json();
    assert_eq!(said["author"], "worker-1");
    // It proposes into the project of its card.
    let mut propose = rig.command(&["--json", "card", "propose", "an idea"]);
    propose.env("WZDR_TOKEN", &run.token).env("WZDR_CARD", &id).current_dir(&rig.root);
    let proposed: support::Ran = propose.output().unwrap().into();
    assert_eq!(proposed.json()["proposal"], "open");
}

fn now() -> Timestamp {
    let since = std::time::UNIX_EPOCH.elapsed().unwrap();
    Timestamp::try_from(since.as_millis()).unwrap()
}

#[test]
fn t9_a_comment_is_read_from_stdin_and_has_a_length() {
    let rig = Rig::with_project();
    let id = card(&rig, "one").to_string();
    let text = "two lines\nfrom a pipe";
    rig.feed(rig.command(&["card", "comment", &id, "-"]), text).ok();
    let comments = rig.get(&format!("/api/cards/{id}/comments"));
    assert_eq!(comments[0]["body"], text);

    let long = "é".repeat(20_001);
    let refused = rig.feed(rig.command(&["--json", "card", "comment", &id, "-"]), &long);
    assert_eq!(refused.code, 1, "{}", refused.err);
    let error: serde_json::Value = serde_json::from_str(&refused.err).unwrap();
    assert_eq!(error["error"]["status"], 400);
    assert_eq!(rig.get(&format!("/api/cards/{id}/comments")).as_array().unwrap().len(), 1);
}

#[test]
fn init_takes_the_folder_and_its_branch() {
    let rig = Rig::new();
    // No `main`: `master`, whatever the checkout is on.
    support::git(&rig.repo, &["branch", "-m", "master"]);
    support::git(&rig.repo, &["switch", "-qc", "topic"]);
    std::fs::create_dir(rig.repo.join("sub")).unwrap();
    let mut command = rig.command(&["--json", "init", "--name", "My App", "--verify", "true"]);
    command.current_dir(rig.repo.join("sub"));
    let made = support::Ran::from(command.output().unwrap()).json();
    assert_eq!(made["slug"], "my-app");
    assert_eq!(made["name"], "My App");
    assert_eq!(made["repo"], rig.repo.to_str().unwrap());
    assert_eq!(made["main_branch"], "master");
    assert_eq!(made["verify_cmd"], "true");
    // Outside any repository.
    let mut outside = rig.command(&["init"]);
    outside.current_dir("/");
    assert_eq!(support::Ran::from(outside.output().unwrap()).code, 1);
}

#[test]
fn what_is_not_there_yet_is_said() {
    let rig = Rig::with_project();
    let id = card(&rig, "one").to_string();
    let deliver = rig.run(&["deliver", &id, "a.txt", "--element", "docs/note"]);
    assert_eq!((deliver.code, deliver.out.as_str()), (1, ""));
    assert!(deliver.err.contains("not built"), "{}", deliver.err);
    let login = rig.run(&["harness", "login", "fake"]);
    assert_eq!(login.code, 1);
    assert!(login.err.contains("this harness has no login"), "{}", login.err);
}

#[test]
fn t13_doctor_names_the_backend_and_its_exit_says_whether_it_runs() {
    // No server is needed.
    let rig = Rig::bare();
    std::fs::create_dir_all(rig.root.join("user/.cargo/bin")).unwrap();
    let backend = if cfg!(target_os = "macos") { "seatbelt" } else { "bubblewrap" };
    if sandbox() {
        let report = rig.run(&["doctor"]).ok();
        for part in [backend, "the self-test passes", "git version", "fake", "claude-code"] {
            assert!(report.contains(part), "`{part}` is not in:\n{report}");
        }
        assert!(report.contains("path = \"~/.cargo/bin\""), "{report}");
        let json = rig.run(&["--json", "doctor"]).json();
        assert_eq!(json["sandbox"]["ok"], true);
        assert_eq!(json["sandbox"]["backend"], backend);
    }
    if cfg!(target_os = "linux") {
        // A `PATH` without bubblewrap.
        let mut command = rig.command(&["--json", "doctor"]);
        command.env("PATH", &rig.root);
        let broken: support::Ran = command.output().unwrap().into();
        assert_eq!(broken.code, 1, "{}", broken.err);
        let report: serde_json::Value = serde_json::from_str(&broken.out).unwrap();
        assert_eq!(report["sandbox"]["ok"], false);
        assert!(report["git"].is_null());
    }
}
