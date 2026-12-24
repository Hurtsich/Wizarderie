//! The installation's assistant (plan I3 §12.2, tests 4–9): `wzdr setup` on a new home, answered by
//! flags or on its input, with the fake harnesses.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use serde_json::Value;
use support::{Ran, Rig, sandbox, say, wait, write_executable};
use wzdr_core::config::{CONFIG_VERSION, Config};

/// A new home that names no port — the server reads 0 as « any free one » — and nothing else.
fn fresh(rig: &Rig, extra: &str) {
    std::fs::create_dir_all(&rig.home).unwrap();
    let config = format!("config_version = {CONFIG_VERSION}\n\n[server]\nport = 0\n{extra}");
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

/// What the assistant says first on a home that is not the default one.
fn export_line(rig: &Rig) -> String {
    format!(
        "This is not the default home: in this shell, `export WZDR_HOME={}` first, and the \
         commands below reach this server.\n",
        rig.home.display()
    )
}

/// The session a one-time code gives, asked of the server with no token: its cookie and its proof;
/// none once the code is spent. Together they are checked to open `/api/whoami` as the user.
fn exchange(page: &str, code: &str) -> Option<(String, String)> {
    let answer = ureq::post(format!("{page}api/session"))
        .header("Content-Type", "application/json")
        .send(serde_json::json!({ "code": code }).to_string())
        .ok()?;
    let set_cookie = answer.headers().get("set-cookie")?.to_str().ok()?;
    let cookie = set_cookie.split(';').next()?.to_owned();
    let body: Value = serde_json::from_str(&answer.into_body().read_to_string().ok()?).ok()?;
    let proof = body["proof"].as_str()?.to_owned();
    let me = ureq::get(format!("{page}api/whoami"))
        .header("Cookie", &cookie)
        .header("Wzdr-Proof", &proof)
        .call()
        .ok()?;
    let who: Value = serde_json::from_str(&me.into_body().read_to_string().ok()?).ok()?;
    (who["type"] == "human").then_some((cookie, proof))
}

fn role_harness(rig: &Rig, name: &str) -> String {
    let roles = rig.get("/api/roles");
    let role = roles.as_array().unwrap().iter().find(|r| r["name"] == name).unwrap().clone();
    role["harness"].as_str().unwrap().to_owned()
}

#[test]
fn t04_a_new_home_gets_a_server_a_lead_two_kinds_of_role_and_a_project() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    assert!(!rig.home.join("server.json").exists() && !rig.home.join("token").exists());
    let ran = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert!(ran.code == 0 || ran.code == 1, "{}", ran.err);

    // The first line is the server's; the second start is on the same port, by another process.
    assert!(ran.err.starts_with("The server answers on http://127.0.0.1:"), "{}", ran.err);
    assert_eq!(ran.err.matches(&export_line(&rig)).count(), 1, "{}", ran.err);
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
    // The home is said once, first; the commands after it are bare.
    assert!(alone.err.contains("`wzdr init`"), "{}", alone.err);
    assert_eq!(alone.err.matches("WZDR_HOME=").count(), 1, "{}", alone.err);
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
    if !sandbox() {
        return;
    }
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
    let qc = at("Which harness runs `qc`? [fake / fake-oneshot, or `keep` it on claude-code]");
    let worker =
        at("Which harness runs `worker`? [fake-oneshot / fake, or `keep` it on claude-code]");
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
    assert!(again.err.contains("lead: `fake`"), "{}", again.err);
    assert!(
        again.err.contains("review: `qc` on `fake-oneshot` (`review.cross_harness = require`)")
            && again.err.contains("wzdr role set qc --harness <id>")
            && again.err.contains("wzdr setting set review.cross_harness prefer"),
        "{}",
        again.err
    );
    assert!(!again.err.contains("Who reviews"), "{}", again.err);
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
    if !sandbox() {
        return;
    }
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

/// `WZDR_LANG=fr`: the questions are French, and so are the answers it reads, beside the English.
#[test]
fn a_french_setup_asks_in_french_and_reads_garder_and_non() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    let mut command = rig.command(&["setup", "--lead", "fake"]);
    command.env("WZDR_LANG", "fr");
    // The login, `qc` kept, the two other roles, the project.
    let ran = rig.feed(command, "non\ngarder\n\n\no\n");
    for said in
        ["Quel harnais fait tourner `qc` ?", "`garder` pour le laisser sur claude-code", "[O/n]"]
    {
        assert!(ran.err.contains(said), "`{said}` is not in:\n{}", ran.err);
    }
    assert!(
        !ran.err.contains("is not an answer") && !ran.err.contains("n'est pas une réponse"),
        "{}",
        ran.err
    );
    assert_eq!(role_harness(&rig, "qc"), "claude-code");
    assert_eq!(role_harness(&rig, "worker"), "fake");
}

#[test]
fn t09_the_server_is_not_started_again_while_a_run_is_active() {
    if !sandbox() {
        return;
    }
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
    if !sandbox() {
        return;
    }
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
    assert!(ran.err.contains("Which harness runs `qc`? [claude-code"), "{}", ran.err);
    assert!(
        ran.err.contains("The role `qc` (review) reviews what the others delivered"),
        "{}",
        ran.err
    );
    assert!(!ran.err.contains("review.cross_harness"), "{}", ran.err);
    assert_eq!(role_harness(&rig, "qc"), "claude-code");
    assert_eq!(rig.get("/api/settings")["cross_harness"], "prefer");
}

#[test]
fn t03_a_lead_that_is_not_used_is_said_and_nothing_changes() {
    if !sandbox() {
        return;
    }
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
         `[lead]` in {}, then `WZDR_HOME={} wzdr stop` and start again.\n",
        rig.home.join("config.toml").display(),
        rig.home.display()
    );

    for args in [
        &["setup", "--yes", "--lead", "fake-oneshot"][..],
        &["setup", "--lead", "fake-oneshot"][..],
    ] {
        let ran = rig.feed(rig.command(args), "");
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert!(ran.err.starts_with(&said), "{args:?}:\n{}", ran.err);
        assert!(ran.err.contains("lead: `fake`"), "{args:?}:\n{}", ran.err);
        assert!(ran.err.contains("review: `qc` on `fake-oneshot`"), "{args:?}:\n{}", ran.err);
        assert_eq!((events(&rig).len(), config(&rig)), before);
    }

    let same = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert_eq!(same.code, 0, "{}", same.err);
    assert!(!same.err.contains("was not used"), "{}", same.err);
    assert!(same.err.contains("lead: `fake`"), "{}", same.err);
    assert!(same.err.contains("review: `qc` on `fake-oneshot`"), "{}", same.err);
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
    if !sandbox() {
        return;
    }
    let rig = Rig::bare();
    claude_with_a_login(&rig);
    // The server probes before the login (its answer is kept a minute), the login runs, the roles
    // are asked about: Enter takes the login, then `keep` keeps `qc` on `claude-code` when the
    // second harness is offered once, then Enter for the rest.
    let ran = rig.feed(rig.command(&["setup", "--lead", "fake-oneshot"]), "\nkeep\n\n\n\n\n\n");
    assert!(ran.code <= 1, "{}", ran.err);
    let err = ran.err;
    assert!(err.contains("claude-code · available"), "the line after the login:\n{err}");
    assert!(!err.contains("claude-code · unavailable"), "{err}");
    // Nothing is moved on the word of a probe that is a minute old: `claude-code` keeps its roles,
    // and the current review choice is printed with how to change it.
    assert_eq!(role_harness(&rig, "worker"), "claude-code", "{err}");
    assert_eq!(role_harness(&rig, "qc"), "claude-code", "{err}");
    assert!(err.contains("Who reviews (`qc`)?"), "{err}");
    assert!(
        err.contains("review: `qc` on `claude-code`")
            && err.contains("wzdr role set qc --harness <id>")
            && err.contains("wzdr setting set review.cross_harness require"),
        "{err}"
    );
}

/// What the last lines of a setup hand to the user: the page and the command that opens it signed
/// in. No token is in anything it prints.
#[test]
fn t11_the_end_gives_the_page_and_the_command_that_opens_it_and_no_token() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    let ran = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert!(ran.code <= 1, "{}", ran.err);
    let port = rig.server_json().unwrap()["port"].clone();
    let page = format!("The page (this machine only): http://127.0.0.1:{port}/ — `wzdr open`");
    assert!(ran.err.contains(&page), "{}", ran.err);
    for secret in [rig.token(), rig.lead_token()] {
        assert!(!ran.err.contains(&secret) && !ran.out.contains(&secret), "{}", ran.err);
    }
    assert!(!ran.err.contains("#token="), "{}", ran.err);
    assert_eq!(ran.err.matches(&export_line(&rig)).count(), 1, "{}", ran.err);
}

#[test]
fn t12_the_page_is_opened_signed_in_by_a_code_good_once_and_never_with_yes() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    let seen = rig.root.join("opened.txt");
    let opener = rig.root.join("browser-stub");
    write_executable(&opener, &format!("#!/bin/sh\necho \"$1\" > {}\n", seen.display()));
    let mut command = rig.command(&["setup", "--lead", "fake"]);
    command.env("BROWSER", &opener);
    let ran = rig.feed(command, "\n\n\n\n\n\n\n\n");
    assert!(ran.err.contains("Open it in your browser now? [Y/n]"), "{}", ran.err);
    let opened =
        wait("the browser", || std::fs::read_to_string(&seen).ok().filter(|t| !t.is_empty()));
    let (page, code) = opened.trim().split_once("#code=").unwrap();
    assert_eq!(code.len(), 10, "{opened}");
    let token = rig.token();
    assert!(!opened.contains(&token) && !ran.err.contains(&token), "{opened}\n{}", ran.err);
    let (cookie, proof) = exchange(page, code).expect("a code signs the page in");
    assert!(cookie.starts_with("wzdr_session_"), "{cookie}");
    assert!(!cookie.contains(&token) && proof != token, "neither half is the token");
    assert_eq!(exchange(page, code), None, "a code is good once");

    // `wzdr open` on the running server: the address shown is bare, the code is typed by hand.
    std::fs::remove_file(&seen).unwrap();
    let mut command = rig.command(&["open"]);
    command.env("BROWSER", &opener);
    let ran: Ran = command.output().unwrap().into();
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(!ran.out.contains('#') && !ran.out.contains(&token), "{}", ran.out);
    let opened =
        wait("the browser", || std::fs::read_to_string(&seen).ok().filter(|t| !t.is_empty()));
    let (page, code) = opened.trim().split_once("#code=").unwrap();
    let typed = format!("{}-{}", &code[..5], &code[5..]);
    assert!(ran.out.contains(&typed), "{}", ran.out);
    // As it is typed: lower case, with its dash.
    assert!(exchange(page, &typed.to_lowercase()).is_some(), "the typed code signs in");

    let rig = new_home();
    let seen = rig.root.join("opened.txt");
    write_executable(
        &rig.root.join("browser-stub"),
        &format!("#!/bin/sh\necho x > {}\n", seen.display()),
    );
    let mut command = rig.command(&["setup", "--yes", "--lead", "fake"]);
    command.env("BROWSER", rig.root.join("browser-stub"));
    let ran: Ran = command.output().unwrap().into();
    assert!(!ran.err.contains("Open it in your browser"), "{}", ran.err);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!seen.exists(), "--yes opens nothing");
}

#[test]
fn t13_a_port_held_by_another_server_is_said_and_another_one_is_taken() {
    if !sandbox() {
        return;
    }
    let holder = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = holder.local_addr().unwrap().port();
    let rig = Rig::bare();
    std::fs::create_dir_all(&rig.home).unwrap();
    std::fs::write(
        rig.home.join("config.toml"),
        format!("config_version = {CONFIG_VERSION}\n\n[server]\nport = {port}\n"),
    )
    .unwrap();
    let ran = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert!(ran.code <= 1, "{}", ran.err);
    assert!(ran.err.contains(&format!("Port {port} ")), "{}", ran.err);
    assert!(ran.err.contains("is taken: another program holds it"), "{}", ran.err);
    assert!(ran.err.contains("export WZDR_HOME=<its folder>"), "{}", ran.err);
    let now = rig.server_json().unwrap()["port"].as_u64().unwrap();
    assert_ne!(now, u64::from(port));
    assert!(config(&rig).contains(&format!("port = {now}")), "{}", config(&rig));

    // A no: nothing is started, nothing is written, and the way out is said.
    let rig = Rig::bare();
    std::fs::create_dir_all(&rig.home).unwrap();
    let text = format!("config_version = {CONFIG_VERSION}\n\n[server]\nport = {port}\n");
    std::fs::write(rig.home.join("config.toml"), &text).unwrap();
    let ran = rig.feed(rig.command(&["setup", "--lead", "fake"]), "n\n");
    assert_eq!(ran.code, 1, "{}", ran.err);
    assert!(ran.err.contains(&format!("port {port} is taken")), "{}", ran.err);
    assert!(!rig.home.join("server.json").exists());
    assert_eq!(config(&rig), text);
    drop(holder);
}

#[test]
fn t14_the_tools_found_are_mounted_on_a_yes_and_left_on_a_no() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    std::fs::create_dir_all(rig.root.join("user/.cargo/bin")).unwrap();
    std::fs::create_dir_all(rig.root.join("user/.rustup")).unwrap();
    let ran = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert!(
        ran.err.contains("Tools found on this machine: ~/.cargo/bin, ~/.rustup"),
        "{}",
        ran.err
    );
    let written = config(&rig);
    assert!(
        written.contains("path = \"~/.cargo/bin\"") && written.contains("path = \"~/.rustup\""),
        "{written}"
    );
    assert!(written.contains("access = \"ro\""), "{written}");
    // The server that runs reads them: it was started again after the write.
    assert!(!ran.err.contains("not started again"), "{}", ran.err);

    let rig = new_home();
    std::fs::create_dir_all(rig.root.join("user/.cargo/bin")).unwrap();
    let before = config(&rig);
    let ran = rig.feed(rig.command(&["setup", "--lead", "fake"]), "n\n\n\n\n\n\n\n\n");
    assert!(ran.err.contains("wzdr doctor"), "{}", ran.err);
    assert!(!config(&rig).contains(".cargo"), "{}", config(&rig));
    assert!(config(&rig).starts_with(&before[..10]));
}

#[test]
fn t15_a_guessed_git_identity_is_said_by_setup_and_by_doctor_and_set_on_an_answer() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    let unset = |rig: &Rig| {
        for key in ["user.name", "user.email"] {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(&rig.repo)
                .args(["config", "--unset", key])
                .output()
                .unwrap();
            assert!(out.status.success());
        }
    };
    unset(&rig);
    let doctor = rig.run(&["doctor"]);
    assert!(doctor.out.contains("git identity: none for"), "{}", doctor.out);

    let ran = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert!(ran.err.contains("git has no name and email for"), "{}", ran.err);
    assert!(ran.err.contains("config user.name"), "{}", ran.err);

    let rig = new_home();
    unset(&rig);
    let ran = rig.feed(
        rig.command(&["setup", "--lead", "fake"]),
        "\n\n\n\n\n\n\nAda Test\nada@example.org\n\n",
    );
    assert!(ran.err.contains("are set for"), "{}", ran.err);
    let get = |key: &str| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&rig.repo)
            .args(["config", "--get", key])
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    assert_eq!(
        (get("user.name").as_str(), get("user.email").as_str()),
        ("Ada Test", "ada@example.org")
    );
    // Set: nothing more is said.
    let again = new_home();
    let doctor = again.run(&["doctor"]);
    assert!(!doctor.out.contains("git identity"), "{}", doctor.out);
}

#[test]
fn t16_a_tool_already_mounted_is_not_proposed_again() {
    if !sandbox() {
        return;
    }
    let rig = Rig::bare();
    fresh(&rig, "\n[[sandbox.mount]]\npath = \"~/.cargo/bin\"\naccess = \"ro\"\n");
    std::fs::create_dir_all(rig.root.join("user/.cargo/bin")).unwrap();
    let ran = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert!(!ran.err.contains("Tools found"), "{}", ran.err);
    assert_eq!(config(&rig).matches("~/.cargo/bin").count(), 1, "{}", config(&rig));
}

#[test]
fn t17_the_home_is_said_once_first_and_a_login_says_no_hermes_key() {
    if !sandbox() {
        return;
    }
    let rig = Rig::bare();
    claude_with_a_login(&rig);
    let ran = rig.run(&["setup", "--yes", "--lead", "fake-oneshot"]);
    assert!(ran.code <= 1, "{}", ran.err);
    // Said before the first command it prints.
    let said = ran.err.find(&export_line(&rig)).unwrap();
    let login = ran.err.find("`wzdr harness login claude-code`").unwrap();
    assert!(said < login, "{}", ran.err);
    assert!(!ran.err.contains("provider's key"), "{}", ran.err);
}

/// A `PATH` of the machine's programs, all but `bwrap`: what a test puts in its place, or nothing.
fn path_without_bwrap(rig: &Rig) -> std::path::PathBuf {
    path_without(rig, "bwrap")
}

/// The same, all but `left_out`.
fn path_without(rig: &Rig, left_out: &str) -> std::path::PathBuf {
    let bin = rig.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for folder in ["/usr/local/bin", "/usr/bin", "/bin"] {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let name = entry.file_name();
            if name != left_out {
                // The first folder that has the name keeps it, as in a `PATH`.
                let _ = std::os::unix::fs::symlink(entry.path(), bin.join(name));
            }
        }
    }
    bin
}

fn run_on(rig: &Rig, path: &std::path::Path, args: &[&str]) -> Ran {
    let mut command = rig.command(args);
    command.env("PATH", path);
    command.output().unwrap().into()
}

/// The machine's own `bwrap` put where the test's was: the repair, the server still running.
fn repair(bin: &std::path::Path) {
    let real = ["/usr/local/bin/bwrap", "/usr/bin/bwrap", "/bin/bwrap"]
        .into_iter()
        .find(|path| std::path::Path::new(path).is_file())
        .unwrap();
    let _ = std::fs::remove_file(bin.join("bwrap"));
    std::os::unix::fs::symlink(real, bin.join("bwrap")).unwrap();
}

const REFUSING: &str = "#!/bin/sh\n[ \"$1\" = --version ] && { echo 'bubblewrap 0.9.0'; exit 0; }\n\
                        echo 'bwrap: setting up uid map: Permission denied' >&2\nexit 1\n";

/// A sandbox that does not run stops the assistant at that step, with its cause and its repair, and
/// no tool proposed; started again after the repair, it takes up there.
fn stops_at_the_sandbox_then_takes_up(stand_in: Option<&str>, cause: &str, gesture: &str) {
    // The rerun needs the machine's own sandbox.
    if !sandbox() || cfg!(target_os = "macos") {
        return;
    }
    let rig = new_home();
    std::fs::create_dir_all(rig.root.join("user/.cargo/bin")).unwrap();
    let bin = path_without_bwrap(&rig);
    if let Some(script) = stand_in {
        write_executable(&bin.join("bwrap"), script);
    }
    let before = config(&rig);

    let stopped = run_on(&rig, &bin, &["setup", "--yes", "--lead", "fake"]);
    say(&stopped.err);
    say(&stopped.out);
    assert_eq!(stopped.code, 1, "{}", stopped.err);
    assert!(stopped.err.contains(cause), "{}", stopped.err);
    assert!(stopped.err.contains(gesture), "{}", stopped.err);
    assert!(stopped.err.contains("takes up from this step"), "{}", stopped.err);
    assert!(!stopped.err.contains("Tools found"), "{}", stopped.err);
    assert!(!stopped.err.contains("step by step"), "{}", stopped.err);
    assert_eq!(config(&rig), before);
    assert_eq!(rig.get("/api/projects").as_array().unwrap().len(), 0);
    let server = rig.server_json().unwrap()["pid"].clone();

    repair(&bin);
    let resumed = run_on(&rig, &bin, &["setup", "--yes", "--lead", "fake"]);
    assert_eq!(resumed.code, 0, "{}\n{}", resumed.out, resumed.err);
    assert!(resumed.err.contains("Tools found on this machine: ~/.cargo/bin"), "{}", resumed.err);
    assert!(resumed.out.contains("[x] sandbox"), "{}", resumed.out);
    assert_eq!(rig.get("/api/projects").as_array().unwrap().len(), 1);
    // The server that saw the failure was asked again, then restarted for the config alone.
    assert_ne!(rig.server_json().unwrap()["pid"], server);
}

#[test]
fn t18_without_bwrap_the_setup_stops_there_and_takes_up_once_it_is_installed() {
    stops_at_the_sandbox_then_takes_up(None, "`bwrap` is not in PATH", "apt install bubblewrap");
}

#[test]
fn t19_with_a_bwrap_that_is_refused_the_setup_names_the_kernel_and_takes_up_after() {
    stops_at_the_sandbox_then_takes_up(Some(REFUSING), "uid map: Permission denied", "sysctl");
}

#[test]
fn t21_a_bwrap_that_does_not_answer_is_not_one_to_install() {
    if cfg!(target_os = "macos") {
        return;
    }
    let rig = new_home();
    let bin = path_without_bwrap(&rig);
    write_executable(&bin.join("bwrap"), "#!/bin/sh\nexit 1\n");
    let ran = run_on(&rig, &bin, &["setup", "--yes", "--lead", "fake"]);
    say(&ran.err);
    say(&ran.out);
    assert_eq!(ran.code, 1, "{}", ran.err);
    assert!(ran.err.contains("does not answer `--version`"), "{}", ran.err);
    let reinstall = format!("{} is there and does not work", bin.join("bwrap").display());
    assert!(ran.err.contains(&reinstall), "{}", ran.err);
    assert!(!ran.err.contains("apt install"), "{}", ran.err);
}

#[test]
fn t22_without_git_the_step_names_it() {
    let rig = new_home();
    let bin = path_without(&rig, "git");
    let ran = run_on(&rig, &bin, &["setup", "--yes", "--lead", "fake"]);
    assert!(ran.out.contains("[ ] git — cannot run `git`: "), "{}\n{}", ran.out, ran.err);
}

#[test]
fn t20_with_no_role_in_a_sandbox_that_fails_the_setup_goes_on_and_proposes_no_tool() {
    if cfg!(target_os = "macos") {
        return;
    }
    let rig = new_home();
    std::fs::create_dir_all(rig.root.join("user/.cargo/bin")).unwrap();
    let bin = path_without_bwrap(&rig);
    assert_eq!(run_on(&rig, &bin, &["setup", "--yes"]).code, 1);
    for role in ["worker", "researcher", "qc"] {
        let set = run_on(&rig, &bin, &["role", "set", role, "--sandbox", "off"]);
        assert_eq!(set.code, 0, "{}", set.err);
    }
    let ran = run_on(&rig, &bin, &["setup", "--yes", "--lead", "fake"]);
    assert_eq!(ran.code, 0, "{}\n{}", ran.out, ran.err);
    assert!(!ran.err.contains("Tools found"), "{}", ran.err);
    assert!(!config(&rig).contains(".cargo"), "{}", config(&rig));
}

#[test]
fn setup_status_without_a_server_points_to_wzdr_setup_and_help_describes_the_assistant() {
    let rig = Rig::bare();
    let status = rig.run(&["setup", "--status"]);
    assert_eq!(status.code, 3, "{}\n{}", status.out, status.err);
    assert!(
        status.err.contains("wzdr setup") && !status.err.contains("wzdr serve --detach"),
        "{}",
        status.err
    );
    let help = rig.run(&["setup", "--help"]);
    assert_eq!(help.code, 0, "{}", help.err);
    assert!(
        help.out.contains("Set up the installation") && help.out.contains("--status"),
        "{}",
        help.out
    );
}

#[test]
fn setup_reports_lead_and_review_without_overwriting_them_when_roles_are_done() {
    if !sandbox() {
        return;
    }
    let mut rig = Rig::bare();
    fresh(&rig, "\n[lead]\nharness = \"fake\"\n");
    rig.serve();
    // Both fake and fake-oneshot are usable, and every active role sits on `fake`: the `lead`
    // and `roles` steps are already `done`, only `project` is missing.
    for role in ["worker", "researcher", "qc"] {
        rig.run(&["role", "set", role, "--harness", "fake"]).ok();
    }
    let before = rig.get("/api/settings")["cross_harness"].clone();
    // Running with --yes must leave the review role and cross-harness rule untouched.
    let ran = rig.run(&["setup", "--yes"]);
    assert_eq!(ran.code, 0, "{}\n{}", ran.out, ran.err);
    assert!(ran.err.contains("lead: `fake`"), "expected lead choice summary:\n{}", ran.err);
    assert!(
        ran.err.contains("review: `qc` on `fake`")
            && ran.err.contains("wzdr role set qc --harness <id>")
            && ran.err.contains("wzdr setting set review.cross_harness require"),
        "expected review choice summary and change commands:\n{}",
        ran.err
    );
    assert!(
        !ran.err.contains("Which harness runs `qc`?"),
        "must not re-ask qc when roles step is already done:\n{}",
        ran.err
    );
    assert_eq!(role_harness(&rig, "qc"), "fake");
    assert_eq!(rig.get("/api/settings")["cross_harness"], before);
}

/// Helper: a complete installation where only `claude-code` is logged in (all default roles sit on
/// `claude-code`, no `role.saved` / `setting.changed` by the user, project registered).
fn complete_single_claude_rig() -> Rig {
    let rig = Rig::bare();
    let program = rig.root.join("claude-stub");
    write_executable(&program, "#!/bin/sh\necho '2.0.0 (stub)'\n");
    fresh(&rig, &format!("\n[harness.claude-code]\nprogram = \"{}\"\n", program.display()));
    let state = rig.home.join("harness/claude-code");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join(".credentials.json"), "{}").unwrap();
    let mut serve = rig.command(&["serve", "--detach"]);
    serve.env_remove("WZDR_FAKE_HARNESS");
    let started: Ran = serve.output().unwrap().into();
    started.ok();
    let mut init = rig.command(&["init"]);
    init.env_remove("WZDR_FAKE_HARNESS");
    let inited: Ran = init.output().unwrap().into();
    inited.ok();
    rig
}

#[test]
fn second_harness_connected_later_is_offered_once_for_review_and_then_remembered() {
    if !sandbox() {
        return;
    }
    // 1. With only claude-code usable and the installation complete, nothing is asked.
    let rig = complete_single_claude_rig();
    let mut first_cmd = rig.command(&["setup"]);
    first_cmd.env_remove("WZDR_FAKE_HARNESS");
    let first = rig.feed(first_cmd, "");
    assert_eq!(first.code, 0, "{}", first.err);
    assert!(!first.err.contains("Who reviews"), "{}", first.err);
    assert!(first.err.contains("lead: `claude-code`"), "{}", first.err);
    assert!(first.err.contains("review: `qc` on `claude-code`"), "{}", first.err);

    // 2. Restart with the fake harness enabled so a second harness is now usable while all roles
    // still sit on claude-code and the installation is otherwise complete.
    rig.run(&["stop"]).ok();
    let started = rig.run(&["serve", "--detach"]);
    started.ok();
    let status = rig.run(&["setup", "--status"]);
    assert_eq!(status.code, 0, "premise: installation is complete:\n{}", status.out);

    // Interactive run offers the other harness once; answering `keep` retains claude-code.
    let second = rig.feed(rig.command(&["setup"]), "keep\n");
    assert_eq!(second.code, 0, "{}", second.err);
    assert!(
        second.err.contains("Who reviews (`qc`)?") && second.err.contains("fake"),
        "expected one-time review prompt:\n{}",
        second.err
    );
    assert_eq!(role_harness(&rig, "qc"), "claude-code");

    // 3. Running setup again does NOT ask again, and prints the summary.
    let third = rig.feed(rig.command(&["setup"]), "");
    assert_eq!(third.code, 0, "{}", third.err);
    assert!(!third.err.contains("Who reviews"), "must not ask again after keep:\n{}", third.err);
    assert!(third.err.contains("review: `qc` on `claude-code`"), "{}", third.err);
    assert_eq!(role_harness(&rig, "qc"), "claude-code");
}

#[test]
fn setup_yes_on_existing_installation_with_second_harness_changes_nothing_and_prints_summary() {
    if !sandbox() {
        return;
    }
    let rig = complete_single_claude_rig();
    rig.run(&["stop"]).ok();
    rig.run(&["serve", "--detach"]).ok();
    let before = (events(&rig).len(), rig.get("/api/settings")["cross_harness"].clone());

    let ran = rig.run(&["setup", "--yes"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(!ran.err.contains("Who reviews"), "{}", ran.err);
    assert!(ran.err.contains("lead: `claude-code`"), "{}", ran.err);
    assert!(
        ran.err.contains("review: `qc` on `claude-code` (`review.cross_harness = prefer`)")
            && ran.err.contains("wzdr role set qc --harness <id>")
            && ran.err.contains("wzdr setting set review.cross_harness require"),
        "{}",
        ran.err
    );
    assert_eq!(role_harness(&rig, "qc"), "claude-code");
    assert_eq!((events(&rig).len(), rig.get("/api/settings")["cross_harness"].clone()), before);
}

#[test]
fn role_set_or_setting_change_counts_as_answering_the_review_question() {
    if !sandbox() {
        return;
    }
    // Case A: user explicitly set `review.cross_harness` via `wzdr setting set`.
    let rig = complete_single_claude_rig();
    rig.run(&["stop"]).ok();
    rig.run(&["serve", "--detach"]).ok();
    rig.run(&["setting", "set", "review.cross_harness", "require"]).ok();
    rig.run(&["setting", "set", "review.cross_harness", "prefer"]).ok();
    let ran = rig.feed(rig.command(&["setup"]), "");
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        !ran.err.contains("Who reviews"),
        "setting change should count as answered:\n{}",
        ran.err
    );
    assert!(ran.err.contains("review: `qc` on `claude-code`"), "{}", ran.err);

    // Case B: user explicitly set `qc`'s harness via `wzdr role set`.
    let rig = complete_single_claude_rig();
    rig.run(&["stop"]).ok();
    rig.run(&["serve", "--detach"]).ok();
    rig.run(&["role", "set", "qc", "--harness", "fake"]).ok();
    for role in ["worker", "researcher"] {
        rig.run(&["role", "set", role, "--harness", "fake"]).ok();
    }
    let ran = rig.feed(rig.command(&["setup"]), "");
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(!ran.err.contains("Who reviews"), "role set should count as answered:\n{}", ran.err);
    assert!(ran.err.contains("review: `qc` on `fake`"), "{}", ran.err);
}

/// Helper: a home with stub `agy` (usable) and stub `claude-code` (installed, NOT logged in yet),
/// with `WZDR_FAKE_HARNESS` removed so only those two harnesses exist.
fn single_agy_then_claude_rig() -> Rig {
    let rig = Rig::bare();
    let agy_stub = rig.root.join("agy-stub");
    write_executable(
        &agy_stub,
        "#!/bin/sh\n[ \"$1\" = --version ] && { echo '1.5.28'; exit 0; }\n\
         [ \"$1\" = login ] && [ \"$2\" = --status ] && exit 0\nexit 0\n",
    );
    let claude_stub = rig.root.join("claude-stub");
    write_executable(&claude_stub, "#!/bin/sh\necho '2.0.0 (stub)'\n");
    fresh(
        &rig,
        &format!(
            "\n[harness.agy]\nprogram = \"{}\"\n\n[harness.claude-code]\nprogram = \"{}\"\n",
            agy_stub.display(),
            claude_stub.display()
        ),
    );
    rig
}

fn run_no_fake(rig: &Rig, args: &[&str]) -> Ran {
    let mut cmd = rig.command(args);
    cmd.env_remove("WZDR_FAKE_HARNESS");
    cmd.output().unwrap().into()
}

fn feed_no_fake(rig: &Rig, args: &[&str], input: &str) -> Ran {
    let mut cmd = rig.command(args);
    cmd.env_remove("WZDR_FAKE_HARNESS");
    rig.feed(cmd, input)
}

fn login_claude_stub(rig: &Rig) {
    let state = rig.home.join("harness/claude-code");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join(".credentials.json"), "{}").unwrap();
}

#[test]
fn setup_forced_moves_on_single_non_default_harness_do_not_suppress_review_offer() {
    if !sandbox() {
        return;
    }
    let rig = single_agy_then_claude_rig();
    // 1. Only agy is usable: `wzdr setup --yes` moves qc, researcher, worker from claude-code to agy.
    let first = run_no_fake(&rig, &["setup", "--yes", "--lead", "agy"]);
    assert_eq!(first.code, 0, "{}\n{}", first.out, first.err);
    assert_eq!(role_harness(&rig, "worker"), "agy");
    assert_eq!(role_harness(&rig, "researcher"), "agy");
    assert_eq!(role_harness(&rig, "qc"), "agy");

    // 2. User later logs in claude-code and restarts the server.
    login_claude_stub(&rig);
    run_no_fake(&rig, &["stop"]).ok();
    run_no_fake(&rig, &["serve", "--detach"]).ok();

    // 3. Interactive `wzdr setup` MUST ask "Who reviews (`qc`)?" once, proposing claude-code.
    let second = feed_no_fake(&rig, &["setup"], "keep\n");
    assert_eq!(second.code, 0, "{}\n{}", second.out, second.err);
    assert!(
        second.err.contains("Who reviews (`qc`)?") && second.err.contains("claude-code"),
        "forced move by setup must not suppress the one-time review question:\n{}",
        second.err
    );
    assert_eq!(role_harness(&rig, "qc"), "agy");

    // 4. Subsequent `wzdr setup` does NOT ask again.
    let third = feed_no_fake(&rig, &["setup"], "");
    assert_eq!(third.code, 0, "{}\n{}", third.out, third.err);
    assert!(!third.err.contains("Who reviews"), "must not ask again after keep:\n{}", third.err);
    assert!(third.err.contains("review: `qc` on `agy`"), "{}", third.err);
}

#[test]
fn user_role_set_after_setup_forced_moves_still_counts_as_answering() {
    if !sandbox() {
        return;
    }
    let rig = single_agy_then_claude_rig();
    let first = run_no_fake(&rig, &["setup", "--yes", "--lead", "agy"]);
    assert_eq!(first.code, 0, "{}\n{}", first.out, first.err);

    // User logs in claude-code and explicitly moves qc (and the other roles) to claude-code.
    login_claude_stub(&rig);
    run_no_fake(&rig, &["stop"]).ok();
    run_no_fake(&rig, &["serve", "--detach"]).ok();
    for role in ["worker", "researcher", "qc"] {
        run_no_fake(&rig, &["role", "set", role, "--harness", "claude-code"]).ok();
    }

    let second = feed_no_fake(&rig, &["setup"], "");
    assert_eq!(second.code, 0, "{}\n{}", second.out, second.err);
    assert!(
        !second.err.contains("Who reviews"),
        "explicit user role set after setup must count as answered:\n{}",
        second.err
    );
    assert!(second.err.contains("review: `qc` on `claude-code`"), "{}", second.err);
}

#[test]
fn answering_qc_harness_when_two_harnesses_are_usable_counts_as_a_choice() {
    if !sandbox() {
        return;
    }
    let mut rig = single_agy_then_claude_rig();
    login_claude_stub(&rig);
    // Temporarily add `fake` so we can park `qc` on a harness that will become unusable.
    rig.serve();
    rig.run(&["role", "set", "worker", "--harness", "agy"]).ok();
    rig.run(&["role", "set", "researcher", "--harness", "agy"]).ok();
    rig.run(&["role", "set", "qc", "--harness", "fake"]).ok();
    rig.run(&["stop"]).ok();

    // Now start with both agy and claude-code usable (no fake harness): qc is unusable, so
    // `wzdr setup` asks "Which harness runs `qc`?". The user deliberately picks `agy` (same as
    // worker) while `claude-code` is also usable.
    run_no_fake(&rig, &["serve", "--detach"]).ok();
    let first = feed_no_fake(&rig, &["setup", "--lead", "agy"], "agy\nn\n");
    assert_eq!(first.code, 0, "{}\n{}", first.out, first.err);
    assert!(first.err.contains("Which harness runs `qc`?"), "{}", first.err);
    assert!(
        !first.err.contains("Who reviews"),
        "answering qc when two harnesses are usable must not re-ask review:\n{}",
        first.err
    );
    assert_eq!(role_harness(&rig, "qc"), "agy");

    // A second run must not ask "Who reviews" either.
    let second = feed_no_fake(&rig, &["setup"], "");
    assert_eq!(second.code, 0, "{}\n{}", second.out, second.err);
    assert!(
        !second.err.contains("Who reviews"),
        "second run must remember choice made when two harnesses were usable:\n{}",
        second.err
    );
    assert!(second.err.contains("review: `qc` on `agy`"), "{}", second.err);
}

#[test]
fn setup_moving_work_role_on_single_harness_keeps_earlier_qc_choice() {
    if !sandbox() {
        return;
    }
    let mut rig = single_agy_then_claude_rig();
    // Temporarily add `fake` so `worker` sits on an unusable harness while the user explicitly
    // sets `qc` to `agy` before running `setup` with only `agy` usable.
    rig.serve();
    rig.run(&["role", "set", "worker", "--harness", "fake"]).ok();
    rig.run(&["role", "set", "researcher", "--harness", "agy"]).ok();
    rig.run(&["role", "set", "qc", "--harness", "agy"]).ok();
    rig.run(&["stop"]).ok();

    // First setup runs with only `agy` usable: it moves `worker` (a work role), not `qc`.
    run_no_fake(&rig, &["serve", "--detach"]).ok();
    let first = run_no_fake(&rig, &["setup", "--yes", "--lead", "agy"]);
    assert_eq!(first.code, 0, "{}\n{}", first.out, first.err);
    assert_eq!(role_harness(&rig, "worker"), "agy");
    assert_eq!(role_harness(&rig, "qc"), "agy");

    // When `claude-code` becomes usable later, the user's explicit `qc` choice must still count.
    login_claude_stub(&rig);
    run_no_fake(&rig, &["stop"]).ok();
    run_no_fake(&rig, &["serve", "--detach"]).ok();
    let second = feed_no_fake(&rig, &["setup"], "");
    assert_eq!(second.code, 0, "{}\n{}", second.out, second.err);
    assert!(
        !second.err.contains("Who reviews"),
        "moving a work role under one harness must not erase an earlier qc choice:\n{}",
        second.err
    );
    assert!(second.err.contains("review: `qc` on `agy`"), "{}", second.err);
}

/// What an assistant stopped half way leaves: mounts in the file, and a server started before them.
fn written_behind_the_server(rig: &Rig) {
    let (mut read, _) = Config::parse(&config(rig)).unwrap();
    read.sandbox.env.insert("WRITTEN_LATE".to_owned(), "1".to_owned());
    std::fs::write(rig.home.join("config.toml"), read.to_toml()).unwrap();
}

fn pid(rig: &Rig) -> u64 {
    rig.server_json().unwrap()["pid"].as_u64().unwrap()
}

#[test]
fn a_config_the_server_has_not_read_is_said_and_the_assistant_starts_it_again() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    assert_eq!(rig.run(&["setup", "--yes", "--lead", "fake"]).code, 0);
    let first = pid(&rig);

    // Comments and layout are no change.
    std::fs::write(rig.home.join("config.toml"), format!("# mine\n{}", config(&rig))).unwrap();
    assert_eq!(rig.get("/api/config")["changed"], false);

    written_behind_the_server(&rig);
    assert_eq!(rig.get("/api/config")["changed"], true);
    let said = "config.toml changed since the server started";
    let status = rig.run(&["setup", "--status"]);
    assert!(status.err.contains(said), "{}", status.err);
    let doctor = rig.run(&["doctor"]);
    assert!(doctor.out.contains(said), "{}", doctor.out);
    // Reading starts nothing.
    assert_eq!(pid(&rig), first);

    // The installation is complete: the assistant has nothing to ask, and still starts the server.
    let ran = rig.run(&["setup", "--yes"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_ne!(pid(&rig), first, "{}", ran.err);
    assert_eq!(rig.get("/api/config")["changed"], false);

    // A file that cannot be read is said, and the server that runs is left alone.
    let second = pid(&rig);
    std::fs::write(rig.home.join("config.toml"), "not toml [").unwrap();
    let ran = rig.run(&["setup", "--yes"]);
    assert!(ran.err.contains("cannot be read"), "{}", ran.err);
    assert_eq!(pid(&rig), second, "{}", ran.err);
}

#[test]
fn an_unfinished_installation_ends_on_the_restart_too() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    assert!(rig.run(&["setup", "--yes", "--lead", "fake"]).code <= 1);
    // Without its project the installation is not complete, and the steps are gone through again.
    assert_eq!(rig.run(&["project", "archive", "repo"]).code, 0);
    let first = pid(&rig);
    written_behind_the_server(&rig);
    let mut command = rig.command(&["setup", "--yes"]);
    let outside = tempfile::tempdir().unwrap();
    command.current_dir(outside.path());
    let ran: Ran = command.output().unwrap().into();
    assert_eq!(ran.code, 1, "the premise: the project is missing\n{}", ran.err);
    assert_ne!(pid(&rig), first, "{}", ran.err);
    assert_eq!(rig.get("/api/config")["changed"], false);
}

/// A restart keeps the port the server had: with another one in the file, it would be said up to date
/// and listen elsewhere.
#[test]
fn a_port_changed_in_the_file_is_left_to_the_two_commands() {
    if !sandbox() {
        return;
    }
    let rig = new_home();
    assert_eq!(rig.run(&["setup", "--yes", "--lead", "fake"]).code, 0);
    let first = pid(&rig);
    let (mut read, _) = Config::parse(&config(&rig)).unwrap();
    read.server.port = 39_999;
    std::fs::write(rig.home.join("config.toml"), read.to_toml()).unwrap();
    let ran = rig.run(&["setup", "--yes"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.err.contains("wzdr serve --detach"), "{}", ran.err);
    assert_eq!(pid(&rig), first, "{}", ran.err);
    assert_eq!(rig.get("/api/config")["changed"], true);
}

#[test]
fn t23_the_check_command_is_asked_with_the_project_and_its_absence_is_said() {
    if !sandbox() {
        return;
    }
    let registered = |rig: &Rig| rig.get("/api/projects")[0]["verify_cmd"].clone();
    let with_a_check = || {
        let rig = new_home();
        std::fs::write(rig.repo.join("Makefile"), "check:\n\ttrue\n").unwrap();
        rig
    };

    // Every default: the command the repository plainly has.
    let rig = with_a_check();
    let ran = rig.feed(rig.command(&["setup", "--lead", "fake"]), "\n\n\n\n\n\n\n\n");
    assert!(ran.err.contains("before a merge (`-`: none) [make check]"), "{}", ran.err);
    assert_eq!(registered(&rig), "make check", "{}", ran.err);
    assert!(!ran.err.contains("no verification"), "{}", ran.err);

    // `--yes` asks nothing and says it, with the command to type.
    let rig = with_a_check();
    let ran = rig.feed(rig.command(&["setup", "--yes", "--lead", "fake"]), "");
    assert_eq!(registered(&rig), Value::Null, "{}", ran.err);
    let told = "cards are merged with no verification. To set one: \
                `wzdr project set repo --verify \"make check\"`.";
    assert!(ran.err.contains(told), "{}", ran.err);
    assert!(!ran.err.contains("before a merge"), "{}", ran.err);
    let show = rig.run(&["project", "show", "repo"]);
    assert!(
        show.out.contains("verify_cmd: none: cards are merged with no verification"),
        "{}",
        show.out
    );

    // Nothing to guess, and an empty answer: accepted, and said.
    let rig = new_home();
    let ran = rig.feed(rig.command(&["setup", "--lead", "fake"]), "\n\n\n\n\n\n\n\n");
    assert!(ran.err.contains("before a merge [empty: none]"), "{}", ran.err);
    assert_eq!(registered(&rig), Value::Null, "{}", ran.err);
    assert!(ran.err.contains("--verify \"<command>\""), "{}", ran.err);
}
