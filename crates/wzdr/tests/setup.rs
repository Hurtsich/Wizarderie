//! The installation's assistant (plan I3 §12.2, tests 4–9): `wzdr setup` on a new home, answered by
//! flags or on its input, with the fake harnesses.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::Value;
use support::{Ran, Rig, sandbox, wait, write_executable};

/// A new home that names no port — the server reads 0 as « any free one » — and nothing else.
fn fresh(rig: &Rig, extra: &str) {
    std::fs::create_dir_all(&rig.home).unwrap();
    let config = format!("config_version = 1\n\n[server]\nport = 0\n{extra}");
    std::fs::write(rig.home.join("config.toml"), config).unwrap();
}

fn new_home() -> Rig {
    let rig = Rig::bare();
    fresh(&rig, "");
    rig
}

fn config(rig: &Rig) -> String {
    std::fs::read_to_string(rig.home.join("config.toml")).unwrap()
}

/// The pid and the port of each « The server answers on … » line, in order.
fn starts(err: &str) -> Vec<(u64, u64)> {
    let words = |line: &str| {
        let port = line.split("127.0.0.1:").nth(1)?.split(' ').next()?.parse().ok()?;
        let pid = line.split("pid ").nth(1)?.trim_end_matches(").").parse().ok()?;
        Some((pid, port))
    };
    err.lines().filter(|line| line.starts_with("The server answers")).filter_map(words).collect()
}

fn events(rig: &Rig) -> Vec<Value> {
    rig.get("/api/events?limit=1000").as_array().unwrap().clone()
}

fn user_events(rig: &Rig, kind: &str) -> usize {
    let mine = events(rig).into_iter().filter(|e| e["kind"] == kind && e["actor"] == "user");
    mine.count()
}

fn role_harness(rig: &Rig, name: &str) -> String {
    let roles = rig.get("/api/roles");
    let role = roles.as_array().unwrap().iter().find(|r| r["name"] == name).unwrap().clone();
    role["harness"].as_str().unwrap().to_owned()
}

#[test]
fn t04_a_new_home_gets_a_server_a_lead_two_kinds_of_role_and_a_project() {
    let rig = new_home();
    assert!(!rig.home.join("server.json").exists() && !rig.home.join("token").exists());
    let ran = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert!(ran.code == 0 || ran.code == 1, "{}", ran.err);

    // The first line is the server's; the second start is on the same port, by another process.
    assert!(ran.err.starts_with("The server answers on http://127.0.0.1:"), "{}", ran.err);
    let seen = starts(&ran.err);
    assert_eq!(seen.len(), 2, "{}", ran.err);
    assert_eq!(seen[0].1, seen[1].1, "the same port");
    assert_ne!(seen[0].0, seen[1].0, "another process");
    assert_eq!(rig.server_json().unwrap()["pid"], seen[1].0);
    assert_eq!(rig.server_json().unwrap()["port"], seen[1].1);
    assert!(rig.home.join("token").is_file());
    assert!(config(&rig).contains("harness = \"fake\""), "{}", config(&rig));

    assert_eq!(role_harness(&rig, "worker"), "fake");
    assert_eq!(role_harness(&rig, "researcher"), "fake");
    assert_eq!(role_harness(&rig, "qc"), "fake-oneshot");
    assert_eq!(rig.get("/api/settings")["cross_harness"], "require");
    let projects = rig.get("/api/projects");
    assert_eq!(projects.as_array().unwrap().len(), 1, "{projects}");
    // Every change is the user's.
    assert_eq!(user_events(&rig, "role.saved"), 3);
    assert_eq!(user_events(&rig, "setting.changed"), 1);
    assert_eq!(user_events(&rig, "project.created"), 1);
    let status = rig.run(&["setup", "--status"]);
    if sandbox() {
        assert_eq!(status.code, 0, "{}\n{}", status.out, status.err);
        assert!(status.out.contains("[x] lead — fake"), "{}", status.out);
        assert_eq!(ran.code, 0, "{}", ran.err);
    }

    // From a folder that is no repository, `--repo` names the one to register; without it the step
    // stays undone and says its command.
    let rig = new_home();
    // Outside every repository, whatever the build folder is inside of.
    let outside = tempfile::tempdir().unwrap();
    let elsewhere = outside.path().to_owned();
    assert!(
        elsewhere.ancestors().all(|folder| !folder.join(".git").exists()),
        "the temp folder is inside a repository"
    );
    let mut command = rig.command(&["setup", "--yes", "--lead", "fake"]);
    command.current_dir(&elsewhere);
    let alone: Ran = command.output().unwrap().into();
    assert!(alone.err.contains("`wzdr init`"), "{}", alone.err);
    assert_eq!(rig.get("/api/projects").as_array().unwrap().len(), 0);
    let repo = rig.repo.to_string_lossy().into_owned();
    let mut command = rig.command(&["setup", "--yes", "--repo", &repo]);
    command.current_dir(&elsewhere);
    let named: Ran = command.output().unwrap().into();
    assert!(named.code <= 1, "{}", named.err);
    assert_eq!(rig.get("/api/projects").as_array().unwrap().len(), 1);
}

/// A program that says a version and is not logged in: installed, not available.
fn claude_stub(rig: &Rig) {
    let program = rig.root.join("claude-stub");
    write_executable(&program, "#!/bin/sh\necho '2.0.0 (stub)'\n");
    let extra = format!(
        "\n[lead]\nharness = \"nothing\"\n\n[harness.claude-code]\nprogram = \"{}\"\n",
        program.display()
    );
    fresh(rig, &extra);
}

#[test]
fn t05_the_answers_on_the_input_are_each_question_with_its_default_and_its_proof() {
    let rig = Rig::bare();
    claude_stub(&rig);
    // The lead (the second harness), the server again, no to the login, the three roles, the setting,
    // the project.
    let answers = "fake-oneshot\n\nn\n\n\n\n\n\n";
    let ran = rig.feed(rig.command(&["setup"]), answers);
    assert!(ran.code <= 1, "{}", ran.err);
    let err = ran.err;
    let at = |needle: &str| {
        let found = err.find(needle);
        found.unwrap_or_else(|| panic!("`{needle}` is not in:\n{err}"))
    };
    // The questions, each with its default.
    let lead = at("Which harness is your own, the lead's? [claude-code]");
    let restart = at("start it again? [Y/n]");
    let login = at("Log the tool's agents in on claude-code? [Y/n]");
    let qc = at("Run the role `qc` (review) on fake? [Y/n]");
    let worker = at("Run the role `worker` (work) on fake-oneshot? [Y/n]");
    let setting = at("`review.cross_harness`");
    let project = at("as a project? [Y/n]");
    assert!(lead < restart && restart < login && login < qc && qc < worker, "{err}");
    assert!(worker < setting && setting < project, "{err}");
    // After each step, its proof.
    assert!(at("[x] lead — fake-oneshot") > restart, "{err}");
    assert!(at("qc · review on fake ·") > qc, "{err}");
    assert!(at("worker · work on fake-oneshot") > worker, "{err}");
    assert!(at("review.cross_harness = require") > setting, "{err}");
    assert!(at("repo · repo · active") > project, "{err}");
    // The no to the login logged nobody in.
    assert!(!rig.home.join("harness").join("claude-code").exists());
    assert_eq!(role_harness(&rig, "qc"), "fake");
}

#[test]
fn t06_a_complete_installation_says_so_asks_nothing_and_changes_nothing() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    rig.run(&["setup", "--yes", "--lead", "fake"]).ok();
    let before = events(&rig).len();
    let again = rig.run(&["setup"]);
    assert_eq!(again.code, 0, "{}", again.err);
    assert_eq!(again.out.lines().count(), 1, "{}", again.out);
    assert!(again.out.contains("complete"), "{}", again.out);
    assert_eq!(again.err, "");
    assert_eq!(events(&rig).len(), before);
}

#[test]
fn t07_without_a_terminal_and_without_yes_it_reads_and_changes_nothing() {
    // On a board: the state and exit 1.
    let rig = Rig::new();
    let before = (events(&rig).len(), config(&rig));
    let read = rig.run(&["setup"]);
    assert_eq!(read.code, 1, "{}", read.err);
    assert_eq!(read.out.lines().count(), 6, "{}", read.out);
    assert_eq!((events(&rig).len(), config(&rig)), before);

    // On a home where no server runs: the client's sentence, and no server started.
    let nobody = Rig::bare();
    let none = nobody.run(&["setup"]);
    assert_eq!(none.code, 3, "{}", none.err);
    assert!(none.err.contains("no server is running"), "{}", none.err);
    assert!(!nobody.home.join("server.json").exists());

    // An address nobody answers at: `--yes` starts nothing either.
    let mut command = nobody.command(&["setup", "--yes"]);
    command.env("WZDR_URL", "http://127.0.0.1:1");
    let refused: Ran = command.output().unwrap().into();
    assert_eq!(refused.code, 3, "{}", refused.err);
    assert!(!nobody.home.join("server.json").exists(), "{}", refused.err);
}

#[test]
fn t08_the_review_goes_to_the_other_harness_and_a_no_leaves_things_as_they_were() {
    // Yes to all: the review on the other harness, and the setting.
    let rig = new_home();
    rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert_eq!(role_harness(&rig, "qc"), "fake-oneshot");
    assert_eq!(rig.get("/api/settings")["cross_harness"], "require");

    // A no to the setting alone.
    let rig = new_home();
    let ran = rig.feed(rig.command(&["setup", "--lead", "fake"]), "\n\n\n\nn\nn\n");
    assert!(ran.err.contains("`review.cross_harness`"), "{}", ran.err);
    // A move says why: the harness it leaves.
    assert!(ran.err.contains("`claude-code` is not installed"), "{}", ran.err);
    assert_eq!(role_harness(&rig, "qc"), "fake-oneshot");
    assert_eq!(rig.get("/api/settings")["cross_harness"], "prefer");

    // A no to the review role: it stays, and the setting is not even proposed.
    let rig = new_home();
    let ran = rig.feed(rig.command(&["setup", "--lead", "fake"]), "\nn\n\n\n");
    assert!(!ran.err.contains("`review.cross_harness`"), "{}", ran.err);
    assert_eq!(role_harness(&rig, "qc"), "claude-code");
    assert_eq!(role_harness(&rig, "worker"), "fake");
    assert_eq!(rig.get("/api/settings")["cross_harness"], "prefer");
}

#[test]
fn t09_the_server_is_not_started_again_while_a_run_is_active() {
    if !sandbox() {
        return;
    }
    let mut rig = Rig::bare();
    rig.serve();
    rig.run(&["init"]).ok();
    rig.run(&["role", "set", "worker", "--harness", "fake", "--sandbox", "off"]).ok();
    let script = "What to do.\n\nfake:\nsleep 120000\n";
    rig.run(&["card", "create", "long", "-d", script, "--assignee", "worker", "--status", "todo"])
        .ok();
    wait("the run", || (rig.get("/api/dispatcher")["running"] == 1).then_some(()));
    let pid = rig.server_json().unwrap()["pid"].clone();

    let ran = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert!(config(&rig).contains("harness = \"fake\""), "{}", ran.err);
    assert_eq!(rig.server_json().unwrap()["pid"], pid, "the server was not started again");
    assert!(
        ran.err.contains("wzdr stop") && ran.err.contains("wzdr serve --detach"),
        "{}",
        ran.err
    );
    assert!(starts(&ran.err).is_empty(), "{}", ran.err);
    // The step is as the running server sees it.
    let status = rig.run(&["setup", "--status"]);
    assert!(status.out.contains("[ ] lead"), "{}", status.out);
    assert_eq!(rig.get("/api/dispatcher")["running"], 1);
}

#[test]
fn t08_with_one_harness_only_nothing_is_proposed_about_another_one() {
    // `claude` is installed and logged in; no fake harness; the review role sits on one that is not there.
    let rig = Rig::bare();
    let program = rig.root.join("claude-stub");
    write_executable(&program, "#!/bin/sh\necho '2.0.0 (stub)'\n");
    fresh(&rig, &format!("\n[harness.claude-code]\nprogram = \"{}\"\n", program.display()));
    let state = rig.home.join("harness/claude-code");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join(".credentials.json"), "{}").unwrap();
    let plain = |args: &[&str]| {
        let mut command = rig.command(args);
        command.env_remove("WZDR_FAKE_HARNESS");
        command
    };
    let started: Ran = plain(&["serve", "--detach"]).output().unwrap().into();
    started.ok();
    let role: Ran = plain(&["role", "set", "qc", "--harness", "hermes"]).output().unwrap().into();
    role.ok();

    let ran: Ran = plain(&["setup", "--yes"]).output().unwrap().into();
    assert!(ran.err.contains("Run the role `qc` (review) on claude-code?"), "{}", ran.err);
    assert!(!ran.err.contains("review.cross_harness"), "{}", ran.err);
    assert_eq!(role_harness(&rig, "qc"), "claude-code");
    assert_eq!(rig.get("/api/settings")["cross_harness"], "prefer");
}

#[test]
fn t03_a_lead_that_is_not_used_is_said_and_nothing_changes() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    rig.run(&["setup", "--yes", "--lead", "fake"]).ok();
    let status = rig.run(&["setup", "--status"]);
    assert_eq!(status.code, 0, "the premise, a complete installation: {}", status.out);
    let before = (events(&rig).len(), config(&rig));
    let said = format!(
        "--lead fake-oneshot was not used: the lead is `fake`. To change it, set `harness` under \
         `[lead]` in {}, then `wzdr stop` and start again.\n",
        rig.home.join("config.toml").display()
    );

    for args in [
        &["setup", "--yes", "--lead", "fake-oneshot"][..],
        &["setup", "--lead", "fake-oneshot"][..],
    ] {
        let ran = rig.feed(rig.command(args), "");
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert_eq!(ran.err, said, "{args:?}");
        assert_eq!((events(&rig).len(), config(&rig)), before);
    }

    let same = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert_eq!((same.code, same.err.as_str()), (0, ""));
}

/// A `claude` that is logged in once `auth login` ran: it writes the file the adapter looks for.
fn claude_with_a_login(rig: &Rig) {
    let program = rig.root.join("claude-login");
    let credentials = rig.home.join("harness/claude-code/.credentials.json");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = auth ]; then mkdir -p \"$(dirname {c})\" && echo {{}} > {c}; \
         else echo '2.0.0 (stub)'; fi\n",
        c = credentials.display()
    );
    write_executable(&program, &script);
    let extra = format!(
        "\n[lead]\nharness = \"fake-oneshot\"\n\n[harness.claude-code]\nprogram = \"{}\"\n",
        program.display()
    );
    fresh(rig, &extra);
}

#[test]
fn t10_a_harness_logged_in_during_the_setup_is_probed_again_and_keeps_its_roles() {
    let rig = Rig::bare();
    claude_with_a_login(&rig);
    // The server probes before the login (its answer is kept a minute), the login runs, the roles
    // are asked about: Enter takes the login, then whatever is left.
    let ran = rig.feed(rig.command(&["setup", "--lead", "fake-oneshot"]), "\n\n\n\n\n\n\n\n");
    assert!(ran.code <= 1, "{}", ran.err);
    let err = ran.err;
    assert!(err.contains("claude-code · available"), "the line after the login:\n{err}");
    assert!(!err.contains("claude-code · unavailable"), "{err}");
    // Nothing is moved on the word of a probe that is a minute old.
    assert_eq!(role_harness(&rig, "worker"), "claude-code", "{err}");
    assert_eq!(role_harness(&rig, "qc"), "claude-code", "{err}");
}
