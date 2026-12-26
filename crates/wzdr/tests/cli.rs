//! The commands against the running server (tests 5–9 and 13).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::json;
use support::{Recorder, Rig, sandbox};
use wzdr_core::config::CONFIG_VERSION;
use wzdr_core::model::{EndCause, RunKind, Timestamp, Usage};
use wzdr_core::snapshot::Launch;
use wzdr_store::{RunEnding, Store};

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
    // A trial needs its steps: it is asked from a source.
    let trial = json!({"kind": "trial", "text": "try it", "form": {"steps": ["go"]}});
    std::fs::write(rig.repo.join("trial.json"), trial.to_string()).unwrap();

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
                "request",
                "ask",
                "1",
                "which?",
                "--kind",
                "decision",
                "--option",
                "a",
                "--option",
                "b",
                "--recommend",
                "1",
            ],
            &user,
            "POST /api/cards/1/requests",
            Some("request.asked"),
        ),
        (
            &["request", "answer", "1", "--choice", "o2"],
            &user,
            "POST /api/requests/1/answer",
            Some("request.answered"),
        ),
        (
            &["request", "applied", "1", "-m", "done"],
            &lead,
            "POST /api/requests/1/applied",
            Some("request.applied"),
        ),
        (&["request", "show", "1"], &user, "GET /api/requests/1", None),
        (
            &["gesture", "1", "Install it", "-d", "apt install it"],
            &user,
            "POST /api/cards/1/gestures",
            Some("card.created"),
        ),
        (&["board", "--mine"], &user, "GET /api/cards?holder=user", None),
        (
            &["request", "ask", "1", "--source", "trial.json"],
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
        (&["ops", "harnesses"], &user, "GET /api/ops/harnesses", None),
        (&["ops", "incidents"], &user, "GET /api/ops/incidents", None),
        (&["ops", "consumption"], &user, "GET /api/ops/consumption", None),
        (&["ops", "consumption", "--days", "30"], &user, "GET /api/ops/consumption?days=30", None),
        (&["ops", "performance", "--days", "90"], &user, "GET /api/ops/performance?days=90", None),
        (&["events", "--limit", "5"], &user, "GET /api/events?tail=5", None),
        (
            &["events", "--kind", "run.", "--card", "1", "--project", "repo", "--actor", "user"],
            &user,
            "GET /api/events?kind=run.&card=1&project=repo&actor=user&limit=100",
            None,
        ),
        (&["events", "--before", "9"], &user, "GET /api/events?before=9&limit=100", None),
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
        let matches = |s: &str| {
            s == *request
                || (request.starts_with("GET /api/ops/consumption")
                    || request.starts_with("GET /api/ops/performance"))
                    && (s.starts_with(&format!("{request}?tz_offset="))
                        || s.starts_with(&format!("{request}&tz_offset=")))
        };
        assert!(seen.iter().any(|s| matches(s)), "{args:?} sent {seen:?}, not {request}");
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
    let labels: Vec<_> = requests[0]["form"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (o["id"].as_str().unwrap(), o["label"].as_str().unwrap(), o["recommended"].clone())
        })
        .collect();
    assert_eq!(labels, [("o1", "a", json!(true)), ("o2", "b", json!(false))]);
    assert_eq!(requests[0]["form"]["why"], "which?");
    assert_eq!(requests[0]["answer"]["choice"], "o2");
    assert_eq!(requests[0]["applied_by"], "lead");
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

/// The source of plan I2 §7.1.
fn source() -> serde_json::Value {
    json!({
      "kind": "decision",
      "text": "Which width for the tile's glyph?",
      "form": {
        "context": "The glyph is cut at 11 mm today.",
        "options": [
          {"id": "keep", "label": "Keep 11 mm", "implies": "nothing changes",
           "pros": ["no reprint"], "cons": ["still hard to read"], "recommended": false},
          {"id": "wider", "label": "Go to 12 mm", "implies": "the twelve tiles are printed again",
           "pros": ["reads at arm's length"], "cons": ["three hours of printing"], "recommended": true}
        ],
        "why": "The reprint is cheap and the complaint came twice.",
        "fields": [
          {"id": "by_when", "label": "Needed by", "kind": {"type": "text"}, "required": false},
          {"id": "copies", "label": "Copies", "kind": {"type": "number", "unit": "pcs"}, "required": false},
          {"id": "sure", "label": "Sure?", "kind": {"type": "check"}, "required": false}
        ],
        "links": [{"text": "the two prints", "url": "https://example.org/prints"}]
      }
    })
}

#[test]
fn t18_a_request_from_a_source_is_shown_answered_by_its_fields_and_applied() {
    let rig = Rig::with_project();
    let id = card(&rig, "one").to_string();
    std::fs::write(rig.repo.join("ask.json"), source().to_string()).unwrap();

    let asked = rig.run(&["--json", "request", "ask", &id, "--source", "ask.json"]).json();
    let request = asked["id"].to_string();
    assert_eq!(asked["form"]["options"][1]["id"], "wider");

    let shown = rig.run(&["request", "show", &request]).ok();
    for part in
        ["Keep 11 mm", "Go to 12 mm (recommended)", "Needed by", "the two prints", "Which width"]
    {
        assert!(shown.contains(part), "`{part}` is not in:\n{shown}");
    }
    assert!(!shown.contains("Keep 11 mm (recommended)"), "{shown}");

    // The source holds the whole request: nothing of it is said again.
    let twice = rig.run(&["request", "ask", &id, "--source", "ask.json", "--kind", "decision"]);
    assert_eq!(twice.code, 2, "{}", twice.err);
    assert!(twice.err.contains("--source"), "{}", twice.err);
    let more = rig.run(&["request", "ask", &id, "words", "--source", "ask.json"]);
    assert_eq!(more.code, 2, "{}", more.err);

    // A value is read as its field's type; the request was asked first to know it.
    let set = ["--set", "by_when=Friday", "--set", "copies=12", "--set", "sure=true"];
    let mut args = vec!["request", "answer", &request, "--choice", "wider"];
    args.extend_from_slice(&set);
    rig.run(&args).ok();
    let answer = rig.get(&format!("/api/requests/{request}"))["answer"].clone();
    assert_eq!(
        answer,
        json!({"choice": "wider", "values": {"by_when": "Friday", "copies": 12.0, "sure": true},
               "text": null})
    );
    let bad = rig.run(&["request", "answer", &request, "--choice", "keep", "--set", "copies=many"]);
    assert_eq!(bad.code, 2, "{}", bad.err);

    let listed = rig.run(&["request", "list"]).ok();
    assert!(listed.contains("answered, to apply"), "{listed}");
    rig.run(&["request", "applied", &request, "-m", "done"]).ok();
    let listed = rig.run(&["request", "list"]).ok();
    assert!(listed.contains("applied by user: done"), "{listed}");
    assert!(listed.contains("Go to 12 mm"), "{listed}");
}

#[test]
fn t19_a_gesture_is_a_card_of_the_user_and_freezes_its_asker() {
    let rig = Rig::with_project();
    let id = card(&rig, "one");
    let made = rig
        .run(&[
            "gesture",
            &id.to_string(),
            "Install the library",
            "-d",
            "apt install …",
            "--freeze",
        ])
        .ok();
    assert!(made.contains("Install the library"), "{made}");
    assert!(made.contains("gesture for #1"), "{made}");

    let mine = rig.run(&["board", "--mine"]).ok();
    assert!(mine.contains("Install the library"), "{mine}");
    assert!(!mine.contains("#1 [backlog] one"), "{mine}");
    let all = rig.run(&["board"]).ok();
    assert!(all.contains("#1 [backlog] one"), "{all}");

    let why = rig.run(&["why", &id.to_string()]).ok();
    assert!(why.contains("frozen"), "{why}");
    assert!(why.contains("Install the library"), "{why}");
    // The description goes by standard input too.
    let mut command = rig.command(&["gesture", &id.to_string(), "Log in", "-d", "-"]);
    command.env_remove("WZDR_TOKEN");
    let fed = rig.feed(command, "run the login command\n");
    assert_eq!(fed.code, 0, "{}", fed.err);
    assert_eq!(rig.get("/api/cards/3")["description"], "run the login command\n");
}

#[test]
fn t16_the_notepad_what_awaits_and_the_logbook() {
    let rig = Rig::with_project();
    let slug = rig.get("/api/projects")[0]["slug"].as_str().unwrap().to_owned();
    // The notepad: add, list, make a card of a note, discard.
    let first = rig.run(&["--json", "note", "add", "Rename the flag\nit confuses"]).json();
    assert_eq!(first["created_by"], "user");
    rig.run(&["note", "add", "second thought"]).ok();
    let listed = rig.run(&["note", "list"]).ok();
    assert!(listed.contains("Rename the flag") && listed.contains("second thought"), "{listed}");
    let made = rig.run(&["note", "card", "1", "--project", &slug]).ok();
    assert!(made.contains("Rename the flag"), "{made}");
    assert!(rig.run(&["board"]).ok().contains("Rename the flag"));
    assert!(!rig.run(&["note", "list"]).ok().contains("Rename the flag"));
    assert!(rig.run(&["note", "list", "--all"]).ok().contains("card #1"));
    rig.run(&["note", "discard", "2"]).ok();
    assert!(rig.run(&["note", "list"]).ok().contains("no note"));
    // A closed note is refused, with the exit code of a rule.
    assert_eq!(rig.run(&["note", "discard", "2"]).code, 1);

    // What awaits: an open request and a gesture.
    let card = card(&rig, "asker").to_string();
    let source = json!({"kind": "trial", "text": "try the new flag", "form": {"steps": ["go"]}});
    std::fs::write(rig.repo.join("ask.json"), source.to_string()).unwrap();
    let file = rig.repo.join("ask.json");
    rig.run(&["request", "ask", &card, "--source", file.to_str().unwrap()]).ok();
    rig.run(&["gesture", &card, "Press the red button", "-d", "carefully"]).ok();
    let waiting = rig.run(&["awaiting"]).ok();
    assert!(waiting.contains("try the new flag"), "{waiting}");
    assert!(waiting.contains("Press the red button"), "{waiting}");
    let nothing = Rig::with_project().run(&["awaiting"]).ok();
    assert!(nothing.contains("nothing waits"), "{nothing}");
    // The same lines as the projection.
    let home: wzdr_core::home::Home = serde_json::from_value(rig.get("/api/home")).unwrap();
    assert_eq!(waiting.trim_end(), wzdr_core::home::lines(&home).join("\n"));

    // The logbook: a request asked is a mark, a run claimed beside the server is a line.
    let marks = rig.run(&["logbook", "--hours", "12"]).ok();
    assert!(marks.contains(&format!("a request was asked (card {card})")), "{marks}");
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
    store.claim_run(&launch, now()).unwrap();
    let book = rig.run(&["logbook", "--hours", "12"]).ok();
    assert!(book.contains(&format!("worker-1 run work on card {id}, still running")), "{book}");
    assert_eq!(rig.run(&["logbook", "--hours", "5"]).code, 1);
}

#[test]
fn t10_a_project_is_described_linked_and_archived() {
    let rig = Rig::with_project();
    rig.run(&["project", "set", "repo", "--description", "A small app", "--status", "scoping"])
        .ok();
    let shown = rig.run(&["project", "show", "repo"]).ok();
    for part in ["scoping", "A small app"] {
        assert!(shown.contains(part), "`{part}` is not in:\n{shown}");
    }
    assert!(shown.contains("local"), "{shown}");
    rig.run(&["project", "set", "repo", "--merge", "pull_request"]).ok();
    let shown = rig.run(&["project", "show", "repo"]).ok();
    assert!(shown.contains("pull_request"), "{shown}");
    assert_eq!(rig.run(&["project", "set", "repo", "--merge", "rebase"]).code, 1);

    // The repository is one project's: `init` again names the project that holds it.
    let again = rig.run(&["init", "--name", "Twin"]);
    assert_eq!(again.code, 1, "{}", again.err);
    assert!(
        again
            .err
            .contains("is already the repository of project `repo`: a repository is one project's"),
        "{}",
        again.err
    );

    // A second repository, a second project: the board draws a block each.
    let second = rig.root.join("second");
    std::fs::create_dir_all(&second).unwrap();
    support::git(&second, &["init", "-q", "-b", "main"]);
    let mut init = rig.command(&["init", "--name", "Second"]);
    init.current_dir(&second);
    support::Ran::from(init.output().unwrap()).ok();
    let board = rig.run(&["board"]).ok();
    assert!(board.contains("== repo [scoping] repo (0)"), "{board}");
    assert!(board.contains("== second [active] Second (0)"), "{board}");

    rig.run(&["project", "link", "second", "repo"]).ok();
    assert_eq!(rig.get("/api/projects/second")["builds_on"], json!(["repo"]));
    rig.run(&["project", "unlink", "second", "repo"]).ok();
    assert_eq!(rig.get("/api/projects/second")["builds_on"], json!([]));

    // An open card keeps the project; once it is archived the project goes, and so does its block.
    let id = rig.run(&["--json", "card", "create", "open", "--project", "second"]).json()["id"]
        .as_i64()
        .unwrap();
    let refused = rig.run(&["project", "archive", "second"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(refused.err.contains("1 open card"), "{}", refused.err);
    rig.run(&["card", "archive", &id.to_string()]).ok();
    rig.run(&["project", "archive", "second"]).ok();
    let board = rig.run(&["board"]).ok();
    assert!(!board.contains("=="), "one project, no block's line:\n{board}");
    rig.run(&["project", "unarchive", "second"]).ok();
    assert!(rig.run(&["board"]).ok().contains("== second"));
}

#[test]
fn t15_a_specification_is_saved_from_its_base_read_listed_and_restored() {
    let rig = Rig::with_project();
    std::fs::write(rig.root.join("f.md"), "# Spec one\n").unwrap();
    std::fs::write(rig.root.join("g.md"), "# Spec two\n").unwrap();
    let file = |name: &str| rig.root.join(name).to_str().unwrap().to_owned();

    // Nothing yet: version 0, and the base to send back.
    let none = rig.run(&["project", "spec", "repo"]);
    assert_eq!((none.code, none.out.as_str()), (0, ""), "{}", none.err);
    assert!(none.err.contains("version 0 — to change it: --set <file> --base 0"), "{}", none.err);

    let saved =
        rig.run(&["project", "spec", "repo", "--set", &file("f.md"), "--base", "0", "-m", "first"]);
    assert_eq!(saved.code, 0, "{}", saved.err);
    let read = rig.run(&["project", "spec", "repo"]);
    assert_eq!(read.code, 0, "{}", read.err);
    assert_eq!(read.out, "# Spec one\n");
    assert!(read.err.contains("version 1 — to change it: --set <file> --base 1"), "{}", read.err);
    let history = rig.run(&["project", "spec", "repo", "--history"]).ok();
    assert!(history.contains("1 · user") && history.contains("first"), "{history}");

    // The text from standard input, a second version, then a restoration.
    let mut stdin = rig.command(&["project", "spec", "repo", "--set", "-", "--base", "1"]);
    stdin.current_dir(&rig.root);
    let second = rig.feed(stdin, "# Spec two\n");
    assert_eq!(second.code, 0, "{}", second.err);
    let restored = rig.run(&["project", "spec", "repo", "--restore", "1"]);
    assert_eq!(restored.code, 0, "{}", restored.err);
    let history = rig.run(&["--json", "project", "spec", "repo", "--history"]).json();
    let versions: Vec<u64> =
        history.as_array().unwrap().iter().map(|v| v["version"].as_u64().unwrap()).collect();
    assert_eq!(versions, [3, 2, 1]);
    assert_eq!(history[0]["note"], "restores version 1");
    assert_eq!(rig.run(&["project", "spec", "repo", "--version", "3"]).ok(), "# Spec one\n");

    // `--set` without `--base` is a usage error; a stale base is a refusal with its sentence.
    let usage = rig.run(&["project", "spec", "repo", "--set", &file("f.md")]);
    assert_eq!(usage.code, 2, "{}", usage.err);
    let stale = rig.run(&["project", "spec", "repo", "--set", &file("g.md"), "--base", "1"]);
    assert_eq!(stale.code, 1, "{}", stale.err);
    assert!(stale.err.contains("changed since version 1 (it is at version 3)"), "{}", stale.err);
}

#[test]
fn t16_setup_status_prints_the_six_steps_and_exits_with_the_state() {
    // A board with no project: six lines, exit 1, and the step that says what to do.
    let rig = Rig::new();
    let first = rig.run(&["setup", "--status"]);
    assert_eq!(first.code, 1, "{}", first.err);
    let lines: Vec<&str> = first.out.lines().collect();
    assert_eq!(lines.len(), 6, "{}", first.out);
    for (line, step) in lines.iter().zip(wzdr_core::setup::STEPS) {
        assert!(line.contains(step), "{line}");
    }
    let project = lines[5];
    assert!(project.starts_with("[ ] project") && project.contains("wzdr init"), "{project}");

    // A lead whose harness runs here, agents to do the roles' work, a project: nothing is left.
    if sandbox() {
        let mut rig = Rig::bare();
        std::fs::create_dir_all(&rig.home).unwrap();
        std::fs::write(
            rig.home.join("config.toml"),
            format!("config_version = {CONFIG_VERSION}\n\n[lead]\nharness = \"fake\"\n"),
        )
        .unwrap();
        rig.serve();
        rig.run(&["init"]).ok();
        let before = rig.run(&["setup", "--status"]);
        assert_eq!(before.code, 1, "{}", before.out);
        assert!(before.out.contains("[ ] roles"), "{}", before.out);
        for role in ["worker", "qc", "researcher"] {
            rig.run(&["role", "set", role, "--harness", "fake"]).ok();
        }
        let done = rig.run(&["setup", "--status"]);
        assert_eq!(done.code, 0, "{}\n{}", done.out, done.err);
        let lines: Vec<&str> = done.out.lines().collect();
        assert_eq!(lines.len(), 6, "{}", done.out);
        assert!(lines.iter().all(|line| line.starts_with("[x] ")), "{}", done.out);
        let state: serde_json::Value =
            serde_json::from_str(&rig.run(&["--json", "setup", "--status"]).out).unwrap();
        assert_eq!(
            (state["complete"].clone(), state["steps"].as_array().unwrap().len()),
            (true.into(), 6)
        );
    }

    // No server: the client's own sentence, exit 3, and the home as it was.
    let nobody = Rig::bare();
    let alone = nobody.run(&["setup", "--status"]);
    assert_eq!(alone.code, 3, "{}", alone.err);
    assert!(alone.err.contains("no server is running"), "{}", alone.err);
    assert!(!nobody.home.join("server.json").exists());
    assert!(!nobody.home.join("token").exists());
}

/// `- name: `path`. Read it …` as `- name: Read it …`: the path differs, the words must not.
fn without_paths(section: &str) -> Vec<String> {
    let line = |line: &str| match (line.find(" `"), line.find("`. ")) {
        (Some(from), Some(to)) => format!("{}{}", &line[..from], &line[to + 1..]),
        _ => line.to_owned(),
    };
    section.lines().map(line).collect()
}

#[test]
fn t10_skills_lists_what_is_installed_and_a_role_prints_what_a_review_run_reads() {
    let rig = Rig::with_project();
    let listing = rig.run(&["skills"]).ok();
    for name in ["asking", "board", "git-in-a-card", "handing-over", "reviewing"] {
        let size = std::fs::metadata(rig.home.join("skills").join(name).join("SKILL.md")).unwrap();
        let line = listing.lines().find(|line| line.starts_with(&format!("{name} · "))).unwrap();
        assert!(line.contains(&format!("{} bytes", size.len())), "{line}");
        assert!(!line.contains("edited") && !line.contains("newer"), "{line}");
    }
    assert!(!listing.contains("over the"), "{listing}");
    let json = rig.run(&["--json", "skills"]).json();
    assert_eq!(json.as_array().unwrap().len(), 5, "{json}");

    // The user's edit and a text beside it are said, each on its own.
    let board = rig.home.join("skills/board/SKILL.md");
    std::fs::write(&board, format!("{}\nMine.\n", std::fs::read_to_string(&board).unwrap()))
        .unwrap();
    std::fs::write(rig.home.join("skills/asking/SKILL.md.new"), "newer").unwrap();
    let listing = rig.run(&["skills"]).ok();
    let find = |name: &str| listing.lines().find(|l| l.starts_with(&format!("{name} · "))).unwrap();
    assert!(find("board").ends_with(" · edited"), "{listing}");
    assert!(find("asking").ends_with(" · newer text beside it"), "{listing}");
    // A skill over the size is named in the last line.
    let big = rig.home.join("skills/big");
    std::fs::create_dir_all(&big).unwrap();
    std::fs::write(big.join("SKILL.md"), format!("---\nname: big\n---\n{}", "x".repeat(8_001)))
        .unwrap();
    let listing = rig.run(&["skills"]).ok();
    assert!(listing.lines().any(|l| l.starts_with("`big` is 8019")), "{listing}");
    std::fs::remove_dir_all(&big).unwrap();

    // The section of a review role is the one a review run's first message holds.
    let section = rig.run(&["skills", "--role", "qc"]).ok();
    assert!(section.contains("reviewing") && !section.contains("git-in-a-card"), "{section}");
    let skills = rig.home.join("skills").display().to_string();
    assert!(section.lines().all(|line| line.contains(&skills)), "{section}");
    let unknown = rig.run(&["skills", "--role", "nobody"]);
    assert_eq!(unknown.code, 1, "{}", unknown.err);

    rig.run(&["role", "set", "worker", "--harness", "fake", "--sandbox", "off"]).ok();
    rig.run(&["role", "set", "qc", "--harness", "fake", "--sandbox", "off"]).ok();
    let script = "What to do.\n\nfake:\ncommit notes/a.txt hi\nmove review\nnext\nsleep 60000\n";
    let args = ["--json", "card", "create", "r", "-d", script, "--assignee", "worker"];
    let args = [&args[..], &["--reviewer", "qc", "--status", "todo"]].concat();
    let id = rig.run(&args).json()["id"].as_i64().unwrap();
    let run = support::wait("the review run", || {
        let runs = rig.get(&format!("/api/cards/{id}/runs"));
        runs.as_array().unwrap().iter().find(|run| run["kind"] == "review").cloned()
    });
    let prompt = rig.home.join("runs").join(run["id"].to_string()).join("context/prompt.md");
    let message = support::wait("the first message", || std::fs::read_to_string(&prompt).ok());
    let (_, held) = message.split_once("## Skills\n\n").unwrap();
    assert_eq!(without_paths(held), without_paths(&section));
}

#[test]
fn t16_a_project_of_two_repositories_is_made_and_worked_from_either_folder() {
    let rig = Rig::with_project();
    let second = rig.root.join("web-shop");
    std::fs::create_dir_all(&second).unwrap();
    support::git(&second, &["init", "-q", "-b", "main"]);
    let run_in = |dir: &std::path::Path, args: &[&str]| {
        let mut command = rig.command(args);
        command.current_dir(dir);
        support::Ran::from(command.output().unwrap())
    };

    // The repository of the current folder is registered under its folder's name.
    let added = run_in(&second, &["project", "repo", "add", "repo"]).ok();
    assert!(added.contains("web-shop") && added.contains("main"), "{added}");
    let listed = rig.run(&["project", "repo", "list", "repo"]).ok();
    assert!(listed.contains("web-shop"), "{listed}");
    let shown = rig.run(&["project", "show", "repo"]).ok();
    assert!(shown.contains("repository: web-shop"), "{shown}");
    assert_eq!(rig.get("/api/projects/repo/repos")[0]["name"], "web-shop");

    // `init` there is refused, the sentence names the project.
    let again = run_in(&second, &["init"]);
    assert_eq!(again.code, 1, "{}", again.err);
    assert!(again.err.contains("project `repo`"), "{}", again.err);

    // From that folder a card is made on the repository; from the first, with `--repo`.
    let made = run_in(&second, &["--json", "card", "create", "x"]).json();
    assert_eq!(made["repo"], "web-shop", "{made}");
    let id = made["id"].as_i64().unwrap();
    let from_first =
        rig.run(&["--json", "card", "create", "y", "--repo", "web-shop"]).json()["id"].clone();
    assert_eq!(rig.card(from_first.as_i64().unwrap())["repo"], "web-shop");
    let plain = rig.run(&["--json", "card", "create", "z"]).json();
    assert!(plain["repo"].is_null(), "{plain}");
    // A parent's repository wins over the folder's.
    let sub =
        run_in(&second, &["--json", "card", "create", "sub", "--parent", &plain["id"].to_string()])
            .json();
    assert!(sub["repo"].is_null(), "{sub}");

    // `card show` and `board` name it after the title.
    let line = format!("#{id} [backlog] x [web-shop]");
    assert!(rig.run(&["card", "show", &id.to_string()]).ok().contains(&line));
    assert!(rig.run(&["board"]).ok().contains(&line));

    // Back on the project's own repository, and a name the project does not have.
    rig.run(&["card", "edit", &id.to_string(), "--repo", ""]).ok();
    assert!(rig.card(id)["repo"].is_null());
    let unknown = rig.run(&["card", "edit", &id.to_string(), "--repo", "nope"]);
    assert_eq!(unknown.code, 1, "{}", unknown.err);
    assert!(unknown.err.contains("web-shop"), "{}", unknown.err);

    // A removal waits for the last card that names the repository.
    rig.run(&["card", "edit", &from_first.to_string(), "--repo", "web-shop"]).ok();
    let refused = rig.run(&["project", "repo", "remove", "repo", "web-shop"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(
        refused.err.contains("2 card(s)") || refused.err.contains("card(s)"),
        "{}",
        refused.err
    );
    for card in [from_first.as_i64().unwrap(), id] {
        rig.run(&["card", "archive", &card.to_string()]).ok();
    }
    rig.run(&["project", "repo", "set", "repo", "web-shop", "--main-branch", "trunk"]).ok();
    assert_eq!(rig.get("/api/projects/repo/repos")[0]["main_branch"], "trunk");
}

/// A new repository `name` beside the rig's own.
fn repository(rig: &Rig, name: &str) -> std::path::PathBuf {
    let folder = rig.root.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    support::git(&folder, &["init", "-q", "-b", "main"]);
    folder
}

/// `wzdr` run from `folder`.
fn run_from(rig: &Rig, folder: &std::path::Path, args: &[&str]) -> support::Ran {
    let mut command = rig.command(args);
    command.current_dir(folder);
    command.output().unwrap().into()
}

/// What a command says in the folder of the archived project `slug`.
fn archived_folder(slug: &str) -> String {
    format!(
        "this folder is the repository of project `{slug}`, which is archived: bring it back with \
         `wzdr project unarchive {slug}`, or name a project with --project"
    )
}

fn cards(rig: &Rig) -> usize {
    rig.get("/api/cards").as_array().unwrap().len()
}

#[test]
fn t01_in_the_folder_of_an_archived_project_no_card_goes_to_another() {
    let rig = Rig::with_project();
    let second = repository(&rig, "second");
    run_from(&rig, &second, &["init"]).ok();
    rig.run(&["project", "archive", "second"]).ok();
    let before = cards(&rig);

    let refused = run_from(&rig, &second, &["card", "create", "x"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(refused.err.contains(&archived_folder("second")), "{}", refused.err);
    assert_eq!(cards(&rig), before, "no card made");

    let named = run_from(&rig, &second, &["--json", "card", "create", "x", "--project", "repo"]);
    assert_eq!(named.code, 0, "{}", named.err);

    // A folder that is no project's falls to the only one left.
    let elsewhere = rig.root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let fallen = run_from(&rig, &elsewhere, &["--json", "card", "create", "y"]).json();
    assert_eq!(fallen["project_id"], rig.get("/api/projects/repo")["id"], "{fallen}");
}

#[test]
fn t02_a_repository_more_of_an_archived_project_is_its_folder_too() {
    let rig = Rig::with_project();
    let second = repository(&rig, "second");
    run_from(&rig, &second, &["init"]).ok();
    let service = repository(&rig, "service");
    let path = service.to_str().unwrap();
    rig.run(&["project", "repo", "add", "second", "--path", path]).ok();
    // A project that stays, inside the folder of the one that goes and listed after it.
    let inner = repository(&rig, "second/third");
    run_from(&rig, &inner, &["init"]).ok();
    rig.run(&["project", "archive", "second"]).ok();
    let before = cards(&rig);

    let refused = run_from(&rig, &service, &["card", "create", "x"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(refused.err.contains(&archived_folder("second")), "{}", refused.err);
    assert_eq!(cards(&rig), before, "no card made");

    // The innermost repository that holds the folder is the one that counts.
    let made = run_from(&rig, &inner, &["--json", "card", "create", "y"]).json();
    assert_eq!(made["project_id"], rig.get("/api/projects/third")["id"], "{made}");
}

#[test]
fn t10_the_operations_are_read_from_the_command_line() {
    // A quiet board needs a sandbox that runs: its failure is an open incident.
    if !sandbox() {
        return;
    }
    let rig = Rig::with_project();
    // The roles run on the fake harness, which is there: a quiet board.
    for role in ["worker", "qc", "researcher"] {
        rig.run(&["role", "set", role, "--harness", "fake"]).ok();
    }
    let quiet = rig.run(&["ops", "incidents"]);
    assert_eq!((quiet.code, quiet.out.trim()), (0, "no incident"), "{}", quiet.err);

    // The body of the route, as it came.
    // (its period is read from the clock: only the instants differ between two asks.)
    let json = rig.run(&["--json", "ops", "consumption", "--days", "7"]).json();
    let route = rig.get("/api/ops/consumption?days=7");
    let from = json["from"].as_i64().unwrap();
    let to = json["to"].as_i64().unwrap();
    // Seven whole days ending with the one holding `to - 1`, aligned to the user's local midnight.
    let span = (to - 1) - from;
    assert!((6 * 86_400_000..7 * 86_400_000).contains(&span), "from={from} to={to} span={span}");
    assert_eq!(json["rows"], route["rows"]);
    assert_eq!(
        (&json["harnesses"], &json["truncated"]),
        (&route["harnesses"], &route["truncated"])
    );
    let refused = rig.run(&["ops", "consumption", "--days", "2"]);
    assert_eq!(refused.code, 1, "{}", refused.out);
    assert!(refused.err.contains("1, 7, 30"), "{}", refused.err);
    let text = rig.run(&["ops", "consumption"]).ok();
    assert!(text.contains("no run in this period"), "{text}");
    let performance = rig.run(&["ops", "performance"]).ok();
    assert!(performance.contains("cycle (first work run to merge): none"), "{performance}");
    // What a harness can do, by its own name: `usage` is the count of its tokens, not a quota.
    let sheets = rig.run(&["ops", "harnesses"]).ok();
    assert!(sheets.contains("steer: stdin · resume: yes · token count: yes"), "{sheets}");

    // The checks, in the order of the plan, and exit 1 when one is failing.
    let diagnostic = rig.run(&["ops", "diagnostic"]);
    let ids: Vec<&str> = diagnostic
        .out
        .lines()
        .filter(|line| !line.trim_start().starts_with("fix:"))
        .filter_map(|line| line.split_whitespace().nth(1))
        .collect();
    let at = |id: &str| {
        ids.iter().position(|found| *found == id).unwrap_or_else(|| panic!("{id}: {ids:?}"))
    };
    let order = ["server", "database", "backup", "dispatcher", "sandbox", "git", "repo:repo"];
    assert!(order.windows(2).all(|pair| at(pair[0]) < at(pair[1])), "{ids:?}");
    assert!(at("repo:repo") < at("lead"), "{ids:?}");
    if sandbox() {
        assert_eq!(diagnostic.code, 0, "{}\n{}", diagnostic.out, diagnostic.err);
    }
    let moved = rig.root.join("moved");
    std::fs::rename(&rig.repo, &moved).unwrap();
    let broken = rig.command(&["ops", "diagnostic"]).current_dir(&rig.root).output().unwrap();
    let broken = support::Ran::from(broken);
    assert_eq!(broken.code, 1, "{}\n{}", broken.out, broken.err);
    let line = broken.out.lines().find(|line| line.contains("repo:repo")).unwrap();
    assert!(line.starts_with("failing"), "{line}");
    std::fs::rename(&moved, &rig.repo).unwrap();

    // The time line reads as a log: at most the limit, the oldest first.
    for id in 1..=4 {
        rig.run(&["card", "create", &format!("card {id}")]).ok();
    }
    let log = rig.run(&["events", "--kind", "card.", "--limit", "3"]).ok();
    let ids: Vec<i64> =
        log.lines().map(|l| l.split(" · ").next().unwrap().parse().unwrap()).collect();
    assert_eq!(ids.len(), 3, "{log}");
    assert!(ids.windows(2).all(|w| w[0] < w[1]), "oldest first: {log}");
    let last = rig.run(&["events", "--limit", "2"]).ok();
    assert_eq!(last.lines().count(), 2, "{last}");
    let nobody = rig.run(&["events", "--kind", "never.heard"]).ok();
    assert_eq!(nobody.trim(), "No event.");
}

#[test]
fn t10_a_message_to_a_run_that_ended_is_kept_as_a_comment() {
    let rig = Rig::with_project();
    let id = rig
        .run(&["--json", "card", "create", "t", "--assignee", "worker", "--status", "todo"])
        .json()["id"]
        .as_i64()
        .unwrap();
    // A run claimed beside the server and ended: nothing of it is live.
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
    let run = store.claim_run(&launch, now()).unwrap().run.id;
    let ending = RunEnding {
        cause: EndCause::Delivered,
        note: None,
        verify: None,
        reset_at: None,
        head_sha: None,
        usage: Usage::default(),
    };
    store.end_run(run, &ending, now()).unwrap();

    let said = rig.run(&["run", "message", &run.to_string(), "are you there?"]).ok();
    assert!(said.contains("not delivered: kept as a comment"), "{said}");
    let json = rig.run(&["--json", "run", "message", &run.to_string(), "again"]).json();
    assert_eq!(
        (json["delivery"].as_str(), json["delivered"].as_bool()),
        (Some("none"), Some(false))
    );
}

/// `why` gives the hour the way the other commands do, in the reader's own zone, and a question
/// that ends a reason takes no full stop after its mark.
#[test]
fn why_says_the_local_hour_and_ends_a_question_once() {
    let rig = Rig::with_project();
    let asked = card(&rig, "asked");
    rig.run(&["card", "freeze", &asked.to_string(), "-m", "what now?"]).ok();
    let id = rig
        .run(&["--json", "card", "create", "worked", "--assignee", "worker", "--status", "todo"])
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
    store.claim_run(&launch, now()).unwrap();

    for (lang, ends) in [("en", "what now?"), ("fr", "what now?")] {
        let said = |id: i64| {
            let mut command = rig.command(&["why", &id.to_string()]);
            command.env("TZ", "Etc/GMT-3").env("WZDR_LANG", lang);
            let ran: support::Ran = command.output().unwrap().into();
            ran.ok()
        };
        let worked = said(id);
        assert!(worked.contains(" +03:00") && !worked.contains("UTC"), "{lang}: {worked}");
        let frozen = said(asked);
        assert!(frozen.trim_end().ends_with(ends), "{lang}: {frozen}");
    }
}

#[test]
fn an_accented_name_is_written_in_plain_letters() {
    let rig = Rig::with_project();
    // By its folder, when no name is given.
    let folder = repository(&rig, "Épicerie d’été");
    let made = run_from(&rig, &folder, &["--json", "init"]).json();
    assert_eq!(made["slug"], "epicerie-d-ete");
    assert_eq!(made["name"], "Épicerie d’été");

    // Two names that come to one slug: the second is refused, the first is untouched.
    let twin = repository(&rig, "twin");
    let refused = run_from(&rig, &twin, &["init", "--name", "Epicerie d'ete"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    let sentence = "a project already has the slug `epicerie-d-ete`: use another one";
    assert!(refused.err.contains(sentence), "{}", refused.err);
    assert_eq!(rig.get("/api/projects/epicerie-d-ete")["name"], "Épicerie d’été");

    // A name with no Latin letter still has a slug; the next one is told what to do, in French too.
    let first = run_from(&rig, &twin, &["--json", "init", "--name", "日本"]).json();
    assert_eq!(first["slug"], "project");
    let dice = repository(&rig, "dice");
    let mut french = rig.command(&["init", "--name", "🎲"]);
    french.current_dir(&dice).env("WZDR_LANG", "fr");
    let refused = support::Ran::from(french.output().unwrap());
    assert_eq!(refused.code, 1, "{}", refused.err);
    let sentence = "un projet a déjà le nom court `project` : choisissez un autre nom";
    assert!(refused.err.contains(sentence), "{}", refused.err);

    // A new name is not a new slug.
    rig.run(&["project", "set", "epicerie-d-ete", "--name", "Marché"]).ok();
    assert_eq!(rig.get("/api/projects/epicerie-d-ete")["name"], "Marché");
}
