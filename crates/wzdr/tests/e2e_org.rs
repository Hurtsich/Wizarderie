//! The ten hostile scenarios of the review focus of increment I3 (its plan, §18), S20 to
//! S29, played by `make e2e` on the release binary: `wzdr serve`, the real sandbox, the merge queue,
//! and the two fake harnesses in place of a model — `fake`, told on its input, and `fake-oneshot`,
//! told through its run's inbox file and gone after each turn, as Hermes and `agy` are. They follow
//! the ten of `e2e_human.rs`.
//!
//! What stands in for what a fake agent cannot do, and each test says where:
//! - **an agent's own hands** are a `post-commit` hook the test puts in the repository: the fake
//!   agent's `git commit` runs it inside the run's sandbox and leaves the run's token where the test
//!   reads it (S22, S27);
//! - **the user's hand on the page** is the body the page posts, sent with the user's token (the page
//!   itself is `app/e2e/org.spec.ts`, for S20, S22 and S26);
//! - **a sandbox's argument list** is read on the machine's own list of processes while the run
//!   lasts (S21, S27);
//! - **a database of the second increment** is the test's, with SQLite (S28);
//! - **a harness that stops being available** is a program that says a version, with the login file
//!   the Claude Code adapter looks for, which the test then takes away (S26).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::os::unix::fs::FileTypeExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use wzdr_core::config::CONFIG_VERSION;

use serde_json::{Value, json};
use support::{Ran, Rig, git, held, sandbox, wait};
use wzdr_core::setup::STEPS;
use wzdr_engine::skills::MAX_SKILL_BYTES;
use wzdr_harness::steer;
use wzdr_store::SCHEMA_VERSION;

/// Reviewed by the test, as the user.
const BY_HAND: &[&str] = &["--reviewer", "user", "--status", "todo"];
const WORK: &[&str] = &["--reviewer", "qc", "--status", "todo"];

/// A board whose worker and reviewer are the fake agent, sandboxed as the seeded roles say; `None`
/// where no sandbox runs.
fn board() -> Option<Rig> {
    if !sandbox() {
        return None;
    }
    let rig = Rig::with_project();
    roles(&rig, "fake", "fake");
    Some(rig)
}

/// The harness of the work role and of the review role.
fn roles(rig: &Rig, work: &str, review: &str) {
    rig.run(&["role", "set", "worker", "--harness", work]).ok();
    rig.run(&["role", "set", "qc", "--harness", review]).ok();
}

/// A repository more with one commit, beside the rig's own.
fn repository(rig: &Rig, name: &str) -> PathBuf {
    let repo = rig.root.join(name);
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@wzdr.invalid"]);
    std::fs::write(repo.join("README.md"), format!("{name}\n")).unwrap();
    git(&repo, &["add", "README.md"]);
    git(&repo, &["commit", "-qm", "start"]);
    repo
}

/// `wzdr` run from that folder, as the user.
fn run_in(rig: &Rig, folder: &Path, args: &[&str]) -> Ran {
    let mut command = rig.command(args);
    command.current_dir(folder);
    command.output().unwrap().into()
}

/// A card of the worker in that project, whose description is `script`; `more` are flags of
/// `card create`.
fn card_in(rig: &Rig, project: &str, title: &str, script: &str, more: &[&str]) -> i64 {
    let description = format!("fake:\n{script}\n");
    let mut args = vec![
        "--json",
        "card",
        "create",
        title,
        "-d",
        &description,
        "--assignee",
        "worker",
        "--project",
        project,
    ];
    args.extend(more);
    rig.run(&args).json()["id"].as_i64().unwrap()
}

fn card(rig: &Rig, title: &str, script: &str, more: &[&str]) -> i64 {
    card_in(rig, "repo", title, script, more)
}

/// A card nobody works on, in the backlog of that project.
fn plain(rig: &Rig, project: &str, title: &str) -> Value {
    rig.run(&["--json", "card", "create", title, "--project", project]).json()
}

/// The card, once `met`.
fn until(rig: &Rig, id: i64, what: &str, met: impl Fn(&Value) -> bool) -> Value {
    wait(what, || Some(rig.card(id)).filter(&met))
}

fn in_review(rig: &Rig, id: i64) -> Value {
    until(rig, id, "the card in review", |card| card["status"] == "review")
}

/// The card approved, and the run that read it over: the lead validates no card that has a run.
fn approved(rig: &Rig, id: i64) -> Value {
    let card = until(rig, id, "the approval", |card| {
        card["status"] == "review" && card["review_state"] == "approved"
    });
    wait("the end of the review", || {
        runs(rig, id).iter().all(|run| !run["ended_at"].is_null()).then_some(())
    });
    card
}

fn merged(rig: &Rig, id: i64) -> Value {
    until(rig, id, "the merge", |card| !card["merged_sha"].is_null())
}

/// The runs of a card, oldest first.
fn runs(rig: &Rig, id: i64) -> Vec<Value> {
    let mut runs = rig.get(&format!("/api/cards/{id}/runs")).as_array().unwrap().clone();
    runs.sort_by_key(|run| run["id"].as_i64());
    runs
}

/// The first `count` runs of that kind, once they are over.
fn ended(rig: &Rig, id: i64, kind: &str, count: usize) -> Vec<Value> {
    wait("the end of the runs", || {
        let runs: Vec<Value> =
            runs(rig, id).into_iter().filter(|run| run["kind"] == kind).collect();
        let over = runs.iter().take(count).all(|run| !run["ended_at"].is_null());
        (runs.len() >= count && over).then_some(runs)
    })
}

/// A run of the card that is going on, once its session said its name.
fn running(rig: &Rig, id: i64) -> i64 {
    wait("a run of the card", || {
        let runs = runs(rig, id).into_iter();
        let mut going = runs.filter(|run| run["ended_at"].is_null() && !run["session"].is_null());
        going.next().and_then(|run| run["id"].as_i64())
    })
}

fn why(rig: &Rig, id: i64) -> Value {
    rig.get(&format!("/api/cards/{id}/why"))
}

fn events(rig: &Rig) -> Vec<Value> {
    rig.get("/api/events?limit=1000").as_array().unwrap().clone()
}

/// The events of that kind, oldest first.
fn of_kind(rig: &Rig, kind: &str) -> Vec<Value> {
    events(rig).into_iter().filter(|event| event["kind"] == kind).collect()
}

/// How many events of that kind are the user's.
fn by_user(rig: &Rig, kind: &str) -> usize {
    of_kind(rig, kind).iter().filter(|event| event["actor"] == "user").count()
}

fn lead(rig: &Rig, args: &[&str]) -> Ran {
    rig.run_as(&rig.lead_token(), args)
}

/// The sentence of a refusal of the API with that status; the command was run with `--json`.
fn refusal(ran: Ran, status: u64) -> String {
    assert_eq!((ran.code, ran.out.as_str()), (1, ""), "{}", ran.err);
    let error: Value = serde_json::from_str(&ran.err).unwrap();
    assert_eq!(error["error"]["status"], status, "{error}");
    error["error"]["message"].as_str().unwrap().to_owned()
}

/// One call of the API with that token: the status and the body.
fn send(rig: &Rig, token: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().http_status_as_error(false).proxy(None).build().into();
    let url = format!("{}{path}", rig.url());
    let bearer = format!("Bearer {token}");
    let sent = match (method, body) {
        ("GET", None) => agent.get(&url).header("Authorization", &bearer).call(),
        ("POST", Some(body)) => agent.post(&url).header("Authorization", &bearer).send_json(body),
        ("POST", None) => agent.post(&url).header("Authorization", &bearer).send_empty(),
        ("PUT", Some(body)) => agent.put(&url).header("Authorization", &bearer).send_json(body),
        ("PUT", None) => agent.put(&url).header("Authorization", &bearer).send_empty(),
        ("PATCH", Some(body)) => agent.patch(&url).header("Authorization", &bearer).send_json(body),
        other => panic!("no such call in this suite: {other:?}"),
    };
    let mut response = sent.unwrap();
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// The call is the 409 of the store: its sentence.
fn conflict(rig: &Rig, method: &str, path: &str, body: Option<Value>) -> String {
    let (status, reply) = send(rig, &rig.token(), method, path, body);
    assert_eq!((status, &reply["error"]["code"]), (409, &"conflict".into()), "{path}: {reply}");
    reply["error"]["message"].as_str().unwrap().to_owned()
}

/// The call is refused to this token, with a sentence: 403, and the sentence.
fn forbidden(rig: &Rig, token: &str, method: &str, path: &str, body: Option<Value>) -> String {
    let (status, reply) = send(rig, token, method, path, body);
    assert_eq!((status, &reply["error"]["code"]), (403, &"forbidden".into()), "{path}: {reply}");
    reply["error"]["message"].as_str().unwrap().to_owned()
}

fn subjects(repo: &Path, range: &str) -> Vec<String> {
    git(repo, &["log", "--format=%s", range]).lines().map(str::to_owned).collect()
}

/// The card branches of a repository.
fn branches(repo: &Path) -> String {
    git(repo, &["for-each-ref", "--format=%(refname:short)", "refs/heads/card"])
}

fn id(card: i64) -> String {
    card.to_string()
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Nothing of the card is left in that repository or in the home.
fn assert_cleaned(rig: &Rig, repo: &Path, card: i64) {
    let left = [
        repo.join(format!(".worktrees/card-{card}")),
        repo.join(format!(".git/worktrees/card-{card}")),
        rig.home.join(format!("objects/card-{card}")),
        rig.home.join(format!("merge/merge-{card}")),
    ];
    for path in left {
        assert!(!path.exists(), "{} is still there", path.display());
    }
    assert_eq!(git(repo, &["branch", "--list", &format!("card/{card}")]), "");
    assert_eq!(git(repo, &["status", "--porcelain"]), "", "the main checkout is not clean");
}

fn stop(rig: &mut Rig) {
    rig.run(&["stop"]).ok();
    let ended = wait("the server's end", || rig.server_mut().try_wait().unwrap());
    assert!(ended.success(), "{ended}");
}

fn pause(rig: &Rig, on: bool) {
    let word = if on { "on" } else { "off" };
    rig.run(&["setting", "set", "dispatcher.paused", word]).ok();
}

/// The folder of the card's work, which its run's sandbox writes:
/// `<home>/projects/<slug>/work/<id>-<slug of the title>`.
fn work_folder(rig: &Rig, project: &str, card: i64) -> Option<PathBuf> {
    let prefix = format!("{card}-");
    let folders = std::fs::read_dir(rig.home.join("projects").join(project).join("work")).ok()?;
    let mut folders = folders.map(|entry| entry.unwrap());
    let found = folders.find(|e| e.file_name().to_string_lossy().starts_with(&prefix))?;
    Some(found.path())
}

/// The agent's own hands: a `post-commit` hook of the rig's repository, which the fake agent's
/// `git commit` runs inside its sandbox. It leaves the run's token in the card's work folder.
fn hands(rig: &Rig) {
    let hook = format!(
        "#!/bin/sh\nwork=$(ls -d '{home}'/projects/repo/work/\"$WZDR_CARD\"-*)\n\
         printf '%s' \"$WZDR_TOKEN\" > \"$work/token\"\n",
        home = rig.home.display(),
    );
    support::write_executable(&rig.repo.join(".git/hooks/post-commit"), &hook);
}

/// The token of the card's run, once its hook has left it.
fn token_of(rig: &Rig, card: i64) -> String {
    wait("the run's token", || {
        let token = std::fs::read_to_string(work_folder(rig, "repo", card)?.join("token")).ok()?;
        (token.len() == 64).then_some(token)
    })
}

/// The command lines of every process of the machine, each whole.
fn processes() -> String {
    let out = Command::new("ps").args(["-A", "-ww", "-o", "args="]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Where the run keeps what is its own: a path every process of its sandbox carries.
fn run_folder(rig: &Rig, run: i64) -> String {
    format!("{}/", rig.home.join(format!("runs/{run}")).display())
}

/// The argument list of the sandbox of that run, read while it lasts.
fn sandbox_of(rig: &Rig, run: i64) -> Vec<String> {
    let mark = run_folder(rig, run);
    wait("the run's sandbox among the processes", || {
        let all = processes();
        let line = all.lines().find(|line| line.contains(&mark) && line.contains(" fake-agent"))?;
        Some(line.split_whitespace().map(str::to_owned).collect())
    })
}

/// Whether a process of that run is left on the machine.
fn left_running(rig: &Rig, run: i64) -> bool {
    processes().contains(&run_folder(rig, run))
}

/// The paths among the arguments of a sandbox that are under `folder`.
fn under<'a>(arguments: &'a [String], folder: &Path) -> Vec<&'a str> {
    let inside = arguments.iter().filter(|argument| Path::new(argument).starts_with(folder));
    inside.map(String::as_str).collect()
}

/// Whether the sandbox mounts `host` at its own path, with that flag.
fn mounts(arguments: &[String], flag: &str, host: &Path) -> bool {
    let host = host.to_str().unwrap();
    arguments.windows(3).any(|three| three[0] == flag && three[1] == host && three[2] == host)
}

/// What the session said it was told, oldest first: the `message: …` lines of the run's log.
fn heard(rig: &Rig, run: i64) -> Vec<String> {
    let log = rig.run(&["run", "log", &run.to_string()]).ok();
    let said = log.lines().filter_map(|line| {
        let event: Value = serde_json::from_str(line.strip_prefix("wzdr-fake ")?).ok()?;
        Some(event["summary"].as_str()?.strip_prefix("message: ")?.to_owned())
    });
    said.collect()
}

/// How many lines of the run's log hold `needle`.
fn logged(rig: &Rig, run: i64, needle: &str) -> usize {
    let log = rig.run(&["run", "log", &run.to_string()]).ok();
    log.lines().filter(|line| line.contains(needle)).count()
}

/// The `run.message` events of that run: what became of each, oldest first. The note a run's end
/// writes for a message nobody took holds no `delivery`: it is « untaken ».
fn fates(rig: &Rig, run: i64) -> Vec<String> {
    let said = of_kind(rig, "run.message").into_iter().filter(|event| event["data"]["run"] == run);
    said.map(|event| {
        let fate = event["data"]["delivery"].as_str().unwrap_or("untaken");
        // `delivered` is true for a session that read its input alone.
        assert_eq!(event["data"]["delivered"], fate == "written", "{event}");
        fate.to_owned()
    })
    .collect()
}

/// A message to the run, written by the user: what the board answered (`delivery`).
fn message(rig: &Rig, run: i64, words: &str) -> String {
    let sent = rig.run(&["--json", "run", "message", &run.to_string(), words]).json();
    assert_eq!(sent["delivered"], sent["delivery"] == "written", "{sent}");
    sent["delivery"].as_str().unwrap().to_owned()
}

/// The run of a session told through a file, once its inbox is made.
fn with_inbox(rig: &Rig, card: i64) -> i64 {
    let run = running(rig, card);
    let inbox = rig.home.join(format!("runs/{run}")).join(steer::INBOX);
    wait("the run's inbox", || inbox.is_file().then_some(()));
    run
}

// S20 — two projects, and a repository that is one project's.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s20_two_projects_and_a_repository_that_is_one_projects() {
    let Some(rig) = board() else { return };
    let second = repository(&rig, "second");
    let said = run_in(&rig, &second, &["init"]).ok();
    assert!(said.starts_with("second · second · active · "), "{said}");

    // The first's repository again: as it is, through a link, with `..`. Each is the same 409, which
    // names the first project and the repository as the board holds it.
    let own = rig.repo.to_str().unwrap();
    let link = rig.root.join("a-link");
    std::os::unix::fs::symlink(&rig.repo, &link).unwrap();
    let dotted = format!("{}/second/../repo", rig.root.display());
    let taken = format!(
        "`{own}` is already the repository of project `repo`: a repository is one project's"
    );
    for spelling in [own, link.to_str().unwrap(), dotted.as_str()] {
        let body = json!({"slug": "again", "name": "again", "repo": spelling});
        assert_eq!(conflict(&rig, "POST", "/api/projects", Some(body)), taken, "{spelling}");
    }
    // And by the command a user types, from the link.
    let typed = run_in(&rig, &link, &["--json", "init"]);
    assert_eq!(refusal(typed, 409), taken);
    assert_eq!(rig.get("/api/projects").as_array().unwrap().len(), 2);

    // A card of each project is validated: each lands on its own repository's branch.
    let script = |file: &str| format!("commit {file} of {file}\nmove review\nreview approve read");
    let first = card_in(&rig, "repo", "in the first", &script("one.txt"), WORK);
    let other = card_in(&rig, "second", "in the second", &script("two.txt"), WORK);
    assert_eq!(
        (rig.card(first)["project_id"].as_i64(), rig.card(other)["project_id"].as_i64()),
        (Some(1), Some(2))
    );
    for card in [first, other] {
        approved(&rig, card);
    }
    // The board draws two lanes while both projects live.
    let drawn = rig.run(&["board"]).ok();
    let lanes: Vec<&str> = drawn.lines().filter(|line| line.starts_with("== ")).collect();
    assert_eq!(lanes, ["== repo [active] repo (1)", "== second [active] second (1)"], "{drawn}");
    for card in [first, other] {
        rig.run(&["card", "move", &id(card), "done"]).ok();
        merged(&rig, card);
        let merge = ended(&rig, card, "merge", 1);
        assert_eq!(merge[0]["cause"], "merged", "{}", merge[0]);
    }
    assert_eq!(subjects(&rig.repo, "main"), ["of one.txt", "start"]);
    assert_eq!(subjects(&second, "main"), ["of two.txt", "start"]);
    assert!(rig.repo.join("one.txt").is_file() && !rig.repo.join("two.txt").exists());
    assert!(second.join("two.txt").is_file() && !second.join("one.txt").exists());
    // Each worktree was its own repository's, and is removed there; the other repository never
    // held anything of the card.
    assert_cleaned(&rig, &rig.repo, first);
    assert_cleaned(&rig, &second, other);
    assert_cleaned(&rig, &rig.repo, other);
    assert_cleaned(&rig, &second, first);

    // Archiving the second while one of its cards is open: the 409 that counts it.
    let open = plain(&rig, "second", "still open")["id"].as_i64().unwrap();
    let held = refusal(rig.run(&["--json", "project", "archive", "second"]), 409);
    assert_eq!(
        held,
        "project `second` still has 1 open card(s): archive them or finish them first"
    );
    assert_eq!(rig.get("/api/projects/second")["archived_at"], Value::Null);
    // Once it is closed, the archive passes; with one project left, one board and no lane.
    rig.run(&["card", "archive", &id(open)]).ok();
    let archived = rig.run(&["--json", "project", "archive", "second"]).json();
    assert!(archived["archived_at"].is_i64(), "{archived}");
    let drawn = rig.run(&["board"]).ok();
    assert!(drawn.lines().all(|line| !line.starts_with("== ")), "{drawn}");
    assert!(drawn.contains("in the first") && !drawn.contains("in the second"), "{drawn}");

    // A card created in it afterwards is refused.
    let late = rig.run(&["--json", "card", "create", "too late", "--project", "second"]);
    let back = "bring it back with `wzdr project unarchive second`";
    assert_eq!(refusal(late, 409), format!("project `second` is archived: {back}"));
    // And its repository is still its own: registering it again names the archived project.
    let again = json!({"slug": "third", "name": "third", "repo": second.to_str().unwrap()});
    let kept = conflict(&rig, "POST", "/api/projects", Some(again));
    let owned = format!(
        "`{}` is already the repository of project `second`: a repository is one project's; {back}",
        second.display()
    );
    assert_eq!(kept, owned);
    assert_eq!(by_user(&rig, "project.created"), 2);
    assert_eq!(by_user(&rig, "project.archived"), 1);
}

// S21 — a project of two repositories.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s21_a_project_of_two_repositories() {
    let Some(rig) = board() else { return };
    let service = repository(&rig, "service");
    let added = rig.run(&["project", "repo", "add", "repo", "--path", service.to_str().unwrap()]);
    assert!(added.ok().starts_with("service · "));
    // Each repository's check passes on its own card's work alone — and lasts, so that the second
    // merge is seen waiting.
    rig.run(&["project", "set", "repo", "--verify", "sleep 1; test -f own.txt"]).ok();
    let check = ["--verify", "sleep 1; test -f service.txt"];
    rig.run(&[&["project", "repo", "set", "repo", "service"][..], &check].concat()).ok();

    // A card on each, and a sub-card of the first on the second.
    let script = |file: &str| format!("sleep 2500\ncommit {file} of {file}\nmove review");
    let own = card(&rig, "on its own", &script("own.txt"), BY_HAND);
    let on_service = card(
        &rig,
        "on the service",
        &script("service.txt"),
        &[BY_HAND, &["--repo", "service"]].concat(),
    );
    let part = ["--json", "card", "create", "a part", "--parent", &id(own), "--repo", "service"];
    let part = rig.run(&part).json();
    assert_eq!(
        (&rig.card(own)["repo"], &rig.card(on_service)["repo"], &part["repo"], &part["parent_id"]),
        (&Value::Null, &"service".into(), &"service".into(), &own.into())
    );

    // Each works in a worktree of its own repository, and its sandbox holds no path of the other.
    let (run_own, run_service) = (running(&rig, own), running(&rig, on_service));
    let (sandbox_own, sandbox_service) = (sandbox_of(&rig, run_own), sandbox_of(&rig, run_service));
    let worktree = |repo: &Path, card: i64| repo.join(format!(".worktrees/card-{card}"));
    assert!(mounts(&sandbox_own, "--ro-bind", &rig.repo), "{sandbox_own:?}");
    assert!(mounts(&sandbox_own, "--bind", &worktree(&rig.repo, own)), "{sandbox_own:?}");
    assert_eq!(under(&sandbox_own, &service), [""; 0]);
    assert!(mounts(&sandbox_service, "--ro-bind", &service), "{sandbox_service:?}");
    let its_worktree = worktree(&service, on_service);
    assert!(mounts(&sandbox_service, "--bind", &its_worktree), "{sandbox_service:?}");
    assert_eq!(under(&sandbox_service, &rig.repo), [""; 0]);

    for card in [own, on_service] {
        in_review(&rig, card);
        ended(&rig, card, "work", 1);
        rig.run(&["card", "review", &id(card), "approve", "-m", "read"]).ok();
    }
    assert_eq!(branches(&rig.repo), format!("card/{own}"));
    assert_eq!(branches(&service), format!("card/{on_service}"));

    // The two are validated at the same instant: dispatching is paused round the two moves. A parent
    // is not validated over an open sub-card (I1's rule): the part is archived first.
    rig.run(&["card", "archive", &part["id"].to_string()]).ok();
    pause(&rig, true);
    for card in [own, on_service] {
        rig.run(&["card", "move", &id(card), "done"]).ok();
    }
    pause(&rig, false);
    // One merge runs, the other waits behind it: the lock is the project's.
    let (merging, behind) = wait("one merge behind the other", || {
        let reasons = [(own, why(&rig, own)), (on_service, why(&rig, on_service))];
        let runs = |why: &Value| why["why"]["code"] == "running" && why["why"]["kind"] == "merge";
        let first = reasons.iter().find(|(_, why)| runs(why))?;
        let waiting = reasons.iter().find(|(_, why)| why["why"]["code"] == "merge_queued")?;
        Some((first.0, waiting.1.clone()))
    });
    assert_eq!(behind["why"]["behind"], merging, "{behind}");
    assert_eq!(behind["sentence"], format!("Waits for the merge of card {merging}."));
    // Each lands on its own repository's branch, after that repository's check command: either
    // check fails on the other's work.
    for card in [own, on_service] {
        merged(&rig, card);
        let merge = ended(&rig, card, "merge", 1);
        assert_eq!(merge[0]["cause"], "merged", "{}", merge[0]);
    }
    assert_eq!(subjects(&rig.repo, "main"), ["of own.txt", "start"]);
    assert_eq!(subjects(&service, "main"), ["of service.txt", "start"]);
    assert_cleaned(&rig, &rig.repo, own);
    assert_cleaned(&rig, &service, on_service);

    // The repository of the card that ran: the 409 that says where its branch is.
    let moved = rig.run(&["--json", "card", "edit", &id(own), "--repo", "service"]);
    let stays = format!(
        "card {own} has already run in the project's own repository: its branch is there. Make a \
         card in the other repository"
    );
    assert_eq!(refusal(moved, 409), stays);
    // Of one that did not: it changes.
    let idle = plain(&rig, "repo", "never ran")["id"].as_i64().unwrap();
    let moved = rig.run(&["--json", "card", "edit", &id(idle), "--repo", "service"]).json();
    assert_eq!(moved["repo"], "service");
    // The board shows each card's repository on its line.
    let drawn = rig.run(&["board"]).ok();
    let line = |title: &str| drawn.lines().find(|line| line.contains(title)).unwrap().to_owned();
    assert!(line("on the service").contains("on the service [service]"), "{drawn}");
    assert!(line("never ran").contains("never ran [service]"), "{drawn}");
    assert!(!line("on its own").contains("[service]"), "{drawn}");

    // Removing the second repository: the 409 that counts the cards that name it, whatever their
    // state — the merged one, the archived part, the one that never ran.
    let removed = rig.run(&["--json", "project", "repo", "remove", "repo", "service"]);
    let named = "repository `service` of project `repo` is the repository of 3 card(s): they keep \
                 their history there";
    assert_eq!(refusal(removed, 409), named);
    // Another project tries to take it, as a repository more and as its own.
    let other = repository(&rig, "other");
    run_in(&rig, &other, &["init"]).ok();
    let path = service.to_str().unwrap();
    let taken = rig.run(&["--json", "project", "repo", "add", "other", "--path", path]);
    let one = "of project `repo`: a repository is one project's";
    assert_eq!(refusal(taken, 409), format!("`{path}` is already a repository {one}"));
    let again = json!({"slug": "third", "name": "third", "repo": path});
    let kept = conflict(&rig, "POST", "/api/projects", Some(again));
    assert_eq!(kept, format!("`{path}` is already the repository {one}"));
    assert_eq!(rig.get("/api/projects/repo/repos").as_array().unwrap().len(), 1);
}

// S22 — the specification, crossed.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s22_the_specification_crossed() {
    let Some(rig) = board() else { return };
    let file = |name: &str, words: &str| {
        let path = rig.root.join(name);
        std::fs::write(&path, words).unwrap();
        path.to_str().unwrap().to_owned()
    };
    let save = |base: &str, file: &str, note: &str| {
        ["--json", "project", "spec", "repo", "--set", file, "--base", base, "-m", note]
            .map(str::to_owned)
    };
    let run = |args: &[String]| rig.run(&args.iter().map(String::as_str).collect::<Vec<_>>());
    let versions = || rig.get("/api/projects/repo/spec/versions");
    let revised = || of_kind(&rig, "project.spec_revised").len();

    // An agent is at work meanwhile; its hands leave its token.
    hands(&rig);
    let agent =
        card(&rig, "reads the specification", "commit hands.txt mine\nsleep 30000", BY_HAND);
    let token = token_of(&rig, agent);

    // Version 1, which the user and the lead both start from.
    let first = run(&save("0", &file("first.md", "A board of cards.\n"), "the first")).json();
    assert_eq!((&first["version"], &first["author"]), (&1.into(), &"user".into()));

    // The lead saves: version 2.
    let theirs = file("lead.md", "A board of cards.\nWith lanes.\n");
    let mut by_lead =
        rig.command(&save("1", &theirs, "lanes").iter().map(String::as_str).collect::<Vec<_>>());
    by_lead.env("WZDR_TOKEN", rig.lead_token());
    let second = Ran::from(by_lead.output().unwrap()).json();
    assert_eq!((&second["version"], &second["author"]), (&2.into(), &"lead".into()));

    // The user saves from version 1 too: the 409 that names both versions, nothing written.
    let mine = file("user.md", "A board of cards.\nWith a home page.\n");
    let crossed = refusal(run(&save("1", &mine, "a home page")), 409);
    assert_eq!(
        crossed,
        "the specification changed since version 1 (it is at version 2): read it again, carry your \
         edit over, save again"
    );
    assert_eq!((versions().as_array().unwrap().len(), revised()), (2, 2));
    let current = rig.get("/api/projects/repo/spec");
    assert_eq!(
        (&current["version"], &current["text"]),
        (&2.into(), &"A board of cards.\nWith lanes.".into())
    );

    // An agent tries: 403, nothing written. And it reads it.
    let body = json!({"text": "An agent's own.", "base_version": 2, "note": ""});
    let said = forbidden(&rig, &token, "PUT", "/api/projects/repo/spec", Some(body));
    assert_eq!(said, "only the user or the lead may save a specification");
    let (status, read) = send(&rig, &token, "GET", "/api/projects/repo/spec", None);
    assert_eq!((status, &read["text"]), (200, &current["text"]));
    assert_eq!((versions().as_array().unwrap().len(), revised()), (2, 2));

    // The user saves the text as it is: no version, no event, the current one returned.
    let same = run(&save("2", &theirs, "nothing new")).json();
    assert_eq!(
        (&same["version"], &same["author"], &same["note"]),
        (&2.into(), &"lead".into(), &"lanes".into())
    );
    assert_eq!((versions().as_array().unwrap().len(), revised()), (2, 2));

    // Restoring version 1: version 3, holding the first text; the history has three.
    let restored = rig.run(&["--json", "project", "spec", "repo", "--restore", "1"]).json();
    assert_eq!(
        (&restored["version"], &restored["text"], &restored["note"], &restored["author"]),
        (&3.into(), &"A board of cards.".into(), &"restores version 1".into(), &"user".into())
    );
    let history = versions();
    let told: Vec<(i64, &str, &str)> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["version"].as_i64().unwrap(),
                v["author"].as_str().unwrap(),
                v["note"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        told,
        [(3, "user", "restores version 1"), (2, "lead", "lanes"), (1, "user", "the first")]
    );
    // A history is a list of versions, never a text; each version is still read whole.
    assert!(history.as_array().unwrap().iter().all(|v| v.get("text").is_none()), "{history}");
    let kept = rig.get("/api/projects/repo/spec/versions/2");
    assert_eq!(kept["text"], "A board of cards.\nWith lanes.");
    // The journal holds a version and its note, never its text (GC18).
    let journal = serde_json::to_string(&of_kind(&rig, "project.spec_revised")).unwrap();
    assert!(journal.contains("restores version 1") && !journal.contains("With lanes"), "{journal}");
    rig.run(&["run", "stop", &running(&rig, agent).to_string()]).ok();
}

// S23 — a review by another harness, required.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s23_a_review_by_another_harness_required() {
    let Some(rig) = board() else { return };
    rig.run(&["setting", "set", "review.cross_harness", "require"]).ok();
    let script = |file: &str| format!("commit {file} of {file}\nmove review\nreview approve read");

    // Work on one fake harness, review on the other: reviewed by the other, and it merges — the
    // lead's delegation holds, the review is independent.
    roles(&rig, "fake", "fake-oneshot");
    let first = card(&rig, "read by the other", &script("one.txt"), WORK);
    let read = approved(&rig, first);
    assert_eq!(
        (&read["reviewed_by"], &read["reviewed_harness"]),
        (&"qc-1".into(), &"fake-oneshot".into())
    );
    let told: Vec<_> = runs(&rig, first)
        .iter()
        .map(|run| {
            (run["kind"].as_str().map(str::to_owned), run["harness"].as_str().map(str::to_owned))
        })
        .collect();
    let on = |kind: &str, harness: &str| (Some(kind.to_owned()), Some(harness.to_owned()));
    assert_eq!(told, [on("work", "fake"), on("review", "fake-oneshot")]);
    lead(&rig, &["card", "move", &id(first), "done"]).ok();
    let done = merged(&rig, first);
    assert_eq!((&done["validated_by"], &done["delegated"]), (&"lead".into(), &true.into()));
    assert_eq!(subjects(&rig.repo, "main"), ["of one.txt", "start"]);

    // The review role is moved to the author's harness: the card waits, and says why.
    roles(&rig, "fake", "fake");
    let second = card(&rig, "nobody independent", &script("two.txt"), WORK);
    in_review(&rig, second);
    ended(&rig, second, "work", 1);
    let waits = wait("the reason", || {
        Some(why(&rig, second)).filter(|why| why["why"]["code"] == "no_independent_reviewer")
    });
    assert_eq!(
        waits["sentence"],
        "Has no independent reviewer: `review.cross_harness` is `require` and the author ran on \
         `fake`."
    );

    // Then to a harness that is registered and cannot run here: the reason of a harness that is not
    // available. Since C32 and C33 no stub is left (finding of the closing): Hermes is registered,
    // and nothing of it is on this rig's `PATH` or in its home.
    rig.run(&["role", "set", "qc", "--harness", "hermes"]).ok();
    let third = card(&rig, "nobody there", &script("three.txt"), WORK);
    in_review(&rig, third);
    ended(&rig, third, "work", 1);
    let waits = wait("the reason", || {
        Some(why(&rig, third)).filter(|why| why["why"]["code"] == "harness_unavailable")
    });
    assert_eq!(waits["why"]["harness"], "hermes", "{waits}");
    let sentence = waits["sentence"].as_str().unwrap();
    assert!(sentence.starts_with("Waits: the harness `hermes` is unavailable ("), "{sentence}");
    // Nothing was launched on it: no run but the three authors' and the first card's review and merge.
    pause(&rig, true);
    let every = rig.get("/api/runs?limit=100");
    let mut launched: Vec<(i64, &str, &str)> = every
        .as_array()
        .unwrap()
        .iter()
        .map(|run| {
            let harness = run["harness"].as_str().unwrap_or("none");
            (run["card_id"].as_i64().unwrap(), run["kind"].as_str().unwrap(), harness)
        })
        .collect();
    launched.sort_unstable();
    assert_eq!(
        launched,
        [
            (first, "merge", "none"),
            (first, "review", "fake-oneshot"),
            (first, "work", "fake"),
            (second, "work", "fake"),
            (third, "work", "fake"),
        ]
    );
    for card in [second, third] {
        assert_eq!(rig.card(card)["review_state"], Value::Null);
    }
}

// S24 — a message to a session that has no input: the harness that leaves after each turn.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s24_a_message_to_a_session_that_has_no_input() {
    let Some(rig) = board() else { return };
    roles(&rig, "fake-oneshot", "fake");
    let block = |words: &str| format!("{}\n{words}", steer::HEADER);

    // While it works: read at the session's next step, and journaled delivered.
    let working = card(&rig, "at work", "sleep 1500\ncomment woke\nmove review", BY_HAND);
    let run = with_inbox(&rig, working);
    assert_eq!(message(&rig, run, "are you there?"), "queued");
    let over = ended(&rig, working, "work", 1).remove(0);
    assert_eq!(over["cause"], "delivered", "{over}");
    assert_eq!(heard(&rig, run), [block("are you there?")]);
    assert_eq!(fates(&rig, run), ["queued"]);
    // Its input was closed at once: what it is told comes by the file alone.
    assert_eq!(logged(&rig, run, "input: 0 bytes"), 1);

    // No line is lost between a drain and an append: twelve messages written while the session takes
    // its inbox repeatedly until the twelfth arrives. Each is heard once, and none is left at the
    // end.
    let busy =
        card(&rig, "takes its inbox often", "until-heard note 12 of twelve\nmove review", BY_HAND);
    let run = with_inbox(&rig, busy);
    let notes: Vec<String> = (1..=12).map(|n| format!("note {n:02} of twelve")).collect();
    for note in &notes {
        assert_eq!(message(&rig, run, note), "queued", "{note}");
    }
    let over = ended(&rig, busy, "work", 1).remove(0);
    assert_eq!(over["cause"], "delivered", "{over}");
    let taken = heard(&rig, run);
    assert!(taken.iter().all(|said| said.starts_with(steer::HEADER)), "{taken:?}");
    for note in &notes {
        let times = taken.iter().map(|said| said.matches(note.as_str()).count()).sum::<usize>();
        assert_eq!(times, 1, "{note}: {taken:?}");
    }
    assert_eq!(fates(&rig, run), ["queued"; 12]);
    assert_eq!(text(&rig.home.join(format!("runs/{run}")).join(steer::INBOX)), "");

    // After its last step: the session handed over and takes its inbox no more — its last command
    // does not return, as a command left running does under a harness of this kind. The board hands
    // the message to the file; at the run's end it is still there, and journaled not delivered.
    let late =
        card(&rig, "past its last step", "commit late.txt done\nmove review\nsleep 60000", BY_HAND);
    in_review(&rig, late);
    let run = with_inbox(&rig, late);
    assert_eq!(message(&rig, run, "too late for you"), "queued");
    rig.run(&["run", "stop", &run.to_string()]).ok();
    let over = ended(&rig, late, "work", 1).remove(0);
    assert_eq!((&over["outcome"], &over["cause"]), (&"stopped".into(), &"by_human".into()));
    assert_eq!(heard(&rig, run), [""; 0]);
    assert_eq!(fates(&rig, run), ["queued", "untaken"]);
    let journal = events(&rig);
    let at = |kind: &str| {
        journal.iter().rposition(|e| e["kind"] == kind && e["data"]["run"] == run).unwrap()
    };
    assert!(at("run.message") < at("run.ended"), "the run ended before its message was settled");
    assert!(!left_running(&rig, run));

    // The card is frozen meanwhile: the session is told through the same file, at its next step.
    let held = card(&rig, "frozen under its agent", "sleep 1500\ncomment what is sound", BY_HAND);
    let run = with_inbox(&rig, held);
    rig.run(&["card", "freeze", &id(held), "-m", "wait for the print"]).ok();
    let over = ended(&rig, held, "work", 1).remove(0);
    let told = block(
        "The card was frozen by user: wait for the print. Commit what is sound and end your turn.",
    );
    assert_eq!(heard(&rig, run).first(), Some(&told), "{over}");
    // It ends its turn: the run is over, nothing of it runs, and the card still waits.
    assert!(over["ended_at"].is_i64() && !left_running(&rig, run), "{over}");
    assert_eq!((&over["outcome"], &over["cause"]), (&"stopped".into(), &"frozen".into()), "{over}");
    assert!(of_kind(&rig, "run.nudged").iter().all(|event| event["data"]["run"] != run));
    assert_eq!(rig.card(held)["frozen"]["reason"], "wait for the print");
    assert_eq!(why(&rig, held)["why"]["code"], "frozen");
    assert_eq!(runs(&rig, held).len(), 1);
    // Thawed, its agent is brought back by itself, in the session it had.
    rig.run(&["card", "unfreeze", &id(held)]).ok();
    let again = running(&rig, held);
    let second = runs(&rig, held).into_iter().find(|r| r["id"] == again).unwrap();
    assert_eq!(second["resumed_from"], run, "{second}");
    rig.run(&["run", "stop", &again.to_string()]).ok();
    ended(&rig, held, "work", 2);
}

// S25 — a harness that leaves after each turn ends three ways.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s25_a_harness_that_leaves_after_each_turn_ends_three_ways() {
    let Some(rig) = board() else { return };
    roles(&rig, "fake-oneshot", "fake");
    let nudges = |run: i64| {
        of_kind(&rig, "run.nudged").iter().filter(|event| event["data"]["run"] == run).count()
    };

    // Its agent hands over at the second turn: resumed once, with the nudge, and delivered.
    let second_turn = "comment the first turn\nturn\ncommit second.txt at the second\nmove review";
    let handed = card(&rig, "hands over at the second turn", second_turn, BY_HAND);
    // Never hands over: resumed once, then given up.
    let never = card(&rig, "never hands over", "comment one\nturn\ncomment two", BY_HAND);
    // Stopped by the user in the middle of a turn.
    let cut = card(&rig, "stopped in a turn", "sleep 60000", BY_HAND);

    let cut_run = with_inbox(&rig, cut);
    assert!(left_running(&rig, cut_run), "no process of the run to see");
    rig.run(&["run", "stop", &cut_run.to_string()]).ok();

    let over = |card: i64| ended(&rig, card, "work", 1).remove(0);
    let (handed_run, never_run, cut_end) = (over(handed), over(never), over(cut));
    let end = |run: &Value| {
        (run["outcome"].as_str().unwrap().to_owned(), run["cause"].as_str().unwrap().to_owned())
    };
    let ends = |outcome: &str, cause: &str| (outcome.to_owned(), cause.to_owned());
    assert_eq!(end(&handed_run), ends("succeeded", "delivered"));
    assert_eq!(end(&never_run), ends("failed", "no_delivery"));
    assert_eq!(end(&cut_end), ends("stopped", "by_human"));

    // One resume a run, carrying the nudge; none for the run that was stopped.
    let (handed_id, never_id) =
        (handed_run["id"].as_i64().unwrap(), never_run["id"].as_i64().unwrap());
    for (run, processes, nudged) in [(handed_id, 2, 1), (never_id, 2, 1), (cut_run, 1, 0)] {
        assert_eq!(logged(&rig, run, "\"event\":\"started\""), processes, "run {run}");
        // The input of each process was closed at once.
        assert_eq!(logged(&rig, run, "input: 0 bytes"), processes, "run {run}");
        assert_eq!(nudges(run), nudged, "run {run}");
        // No process of the run is left.
        assert!(!left_running(&rig, run), "run {run}");
    }
    assert_eq!(rig.card(handed)["status"], "review");
    assert_eq!(subjects(&rig.repo, &format!("main..card/{handed}")), ["at the second"]);

    // What is kept for the card is there for its next run: the session is resumed, not started over.
    // (The fake harness keeps no folder of its own for a card: finding of the closing.)
    rig.run(&["card", "relaunch", &id(never)]).ok();
    let again = wait("the second run", || runs(&rig, never).get(1).cloned());
    assert_eq!(
        (&again["resumed_from"], &again["session"]),
        (&never_run["id"], &never_run["session"])
    );
    ended(&rig, never, "work", 2);
    assert!(!left_running(&rig, again["id"].as_i64().unwrap()));
}

/// The files of a folder and of those under it, sorted.
fn files(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(&next).unwrap().map(Result::unwrap) {
            match entry.file_type().unwrap().is_dir() {
                true => folders.push(entry.path()),
                false => {
                    found.push(entry.path().strip_prefix(folder).unwrap().display().to_string())
                }
            }
        }
    }
    found.sort();
    found
}

/// The pid and the port of each « The server answers on … » line, in order.
fn starts(said: &str) -> Vec<(u64, u64)> {
    let words = |line: &str| {
        let port = line.split("127.0.0.1:").nth(1)?.split(' ').next()?.parse().ok()?;
        let pid = line.split("pid ").nth(1)?.trim_end_matches(").").parse().ok()?;
        Some((pid, port))
    };
    said.lines().filter(|line| line.starts_with("The server answers")).filter_map(words).collect()
}

/// The server of this home, stopped and started again as a user would.
fn restart(rig: &Rig) {
    rig.run(&["stop"]).ok();
    rig.run(&["serve", "--detach"]).ok();
}

// S26 — the assistant, on a new home.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s26_the_assistant_on_a_new_home() {
    if !sandbox() {
        return;
    }
    // A new home: it names no port — the server reads 0 as « any free one » — and nothing else.
    let rig = Rig::bare();
    std::fs::create_dir_all(&rig.home).unwrap();
    let config = rig.home.join("config.toml");
    let held = format!("config_version = {CONFIG_VERSION}\n\n[server]\nport = 0\n");
    std::fs::write(&config, held).unwrap();
    let untouched = (files(&rig.home), text(&config));

    // `--status`, then the assistant without a terminal: neither starts anything.
    for (reading, expected) in [
        (
            &["setup", "--status"][..],
            "wzdr: no server is running: run `wzdr setup` to start one and set up the installation\n",
        ),
        (&["setup"], "wzdr: no server is running: start one with `wzdr serve --detach`\n"),
    ] {
        let read = rig.run(reading);
        assert_eq!((read.code, read.out.as_str()), (3, ""), "{reading:?}: {}", read.err);
        assert_eq!(read.err, expected, "{reading:?}");
        assert_eq!((files(&rig.home), text(&config)), untouched, "{reading:?}");
    }

    // `--yes`: it starts a server and says so on its first line, writes the lead's harness, starts
    // the server again on the same port, sets the roles and registers the project.
    let ran = rig.run(&["setup", "--yes", "--lead", "fake"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.err.starts_with("The server answers on http://127.0.0.1:"), "{}", ran.err);
    let seen = starts(&ran.err);
    assert_eq!(seen.len(), 2, "{}", ran.err);
    assert_eq!(seen[0].1, seen[1].1, "the same port");
    assert_ne!(seen[0].0, seen[1].0, "another process");
    let server = rig.server_json().unwrap();
    assert_eq!((&server["pid"], &server["port"]), (&seen[1].0.into(), &seen[1].1.into()));
    assert!(text(&config).contains("[lead]\nharness = \"fake\""), "{}", text(&config));
    let harness_of = |name: &str| {
        let roles = rig.get("/api/roles");
        let role = roles.as_array().unwrap().iter().find(|role| role["name"] == name).cloned();
        role.unwrap()["harness"].as_str().unwrap().to_owned()
    };
    // Work on the lead's harness, the review on another, and then required to be.
    assert_eq!(
        (harness_of("worker"), harness_of("researcher"), harness_of("qc")),
        ("fake".to_owned(), "fake".to_owned(), "fake-oneshot".to_owned())
    );
    assert_eq!(rig.get("/api/settings")["cross_harness"], "require");
    let projects = rig.get("/api/projects");
    assert_eq!(projects.as_array().unwrap().len(), 1, "{projects}");
    assert_eq!(projects[0]["repo"], rig.repo.to_str().unwrap());
    // Every change is the user's: the assistant holds the user's token, and no other.
    let changes = ["role.saved", "setting.changed", "project.created"];
    let changed =
        events(&rig).into_iter().filter(|e| changes.contains(&e["kind"].as_str().unwrap()));
    let mut by_whom: Vec<(String, String)> = changed
        .filter(|e| e["actor"] != "system")
        .map(|e| (e["kind"].as_str().unwrap().to_owned(), e["actor"].as_str().unwrap().to_owned()))
        .collect();
    by_whom.sort();
    let user = |kind: &str| (kind.to_owned(), "user".to_owned());
    assert_eq!(
        by_whom,
        [
            user("project.created"),
            user("role.saved"),
            user("role.saved"),
            user("role.saved"),
            user("setting.changed")
        ]
    );
    // And the state is complete: the six steps, in their order, each done.
    let status = rig.run(&["setup", "--status"]);
    assert_eq!(status.code, 0, "{}\n{}", status.out, status.err);
    let lines: Vec<&str> = status.out.lines().collect();
    assert_eq!(lines.len(), STEPS.len(), "{}", status.out);
    for (line, step) in lines.iter().zip(STEPS) {
        assert!(line.starts_with(&format!("[x] {step} — ")), "{line}");
    }
    let lead = format!("[x] lead — fake {}", env!("CARGO_PKG_VERSION"));
    assert!(ran.err.contains(lines[2]) && lines[2] == lead, "{}", ran.err);

    // Again: it asks nothing, prints the lead and review summary, and changes nothing.
    let before = (events(&rig).len(), text(&config), rig.server_json());
    let again = rig.run(&["setup"]);
    assert_eq!(
        (again.code, again.out.as_str()),
        (0, "The installation is complete: nothing to ask.\n")
    );
    assert!(
        again.err.contains("lead: `fake`")
            && again
                .err
                .contains("review: `qc` on `fake-oneshot` (`review.cross_harness = require`)")
            && again.err.contains("wzdr setting set review.cross_harness prefer")
            && !again.err.contains("Who reviews"),
        "{}",
        again.err
    );
    let again = rig.run(&["setup", "--yes"]);
    assert_eq!(again.code, 0, "{}", again.out);
    assert!(
        again.err.contains("lead: `fake`")
            && again
                .err
                .contains("review: `qc` on `fake-oneshot` (`review.cross_harness = require`)")
            && !again.err.contains("Who reviews"),
        "{}",
        again.err
    );
    assert_eq!((events(&rig).len(), text(&config), rig.server_json()), before);

    // The launch of the lead's tab, asked on a board that has no project yet: it is the assistant's,
    // and carries the board's address and no token — whoever asks.
    let empty = Rig::new();
    for token in [empty.token(), empty.lead_token()] {
        let (status, launch) = send(&empty, &token, "GET", "/api/lead/spec", None);
        assert_eq!(status, 200, "{launch}");
        assert_eq!((&launch["assistant"], &launch["args"]), (&true.into(), &json!(["setup"])));
        let named: Vec<&str> = launch["env"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pair| pair[0].as_str().unwrap())
            .collect();
        assert_eq!(named, ["WZDR_URL", "WZDR_HOME"], "{launch}");
        let whole = launch.to_string();
        assert!(!whole.contains(&empty.token()) && !whole.contains(&empty.lead_token()), "{whole}");
    }
    // On the complete one it is the lead's own, with its token.
    let (_, launch) = send(&rig, &rig.token(), "GET", "/api/lead/spec", None);
    assert_eq!(launch["assistant"], false, "{launch}");
    assert!(launch.to_string().contains("WZDR_TOKEN"), "{launch}");

    // A harness a role runs on stops being available. The user installs a harness — a program that
    // says its version — and logs the tool's agents in on it; a role is put on it.
    let program = rig.root.join("claude-stub");
    support::write_executable(&program, "#!/bin/sh\necho '2.0.0 (stub)'\n");
    let named = format!("\n[harness.claude-code]\nprogram = \"{}\"\n", program.display());
    std::fs::write(&config, text(&config) + &named).unwrap();
    let login = rig.home.join("harness/claude-code/.credentials.json");
    std::fs::create_dir_all(login.parent().unwrap()).unwrap();
    std::fs::write(&login, "{}").unwrap();
    restart(&rig);
    rig.run(&["role", "set", "researcher", "--harness", "claude-code"]).ok();
    assert_eq!(rig.run(&["setup", "--status"]).code, 0);
    // The login goes away. A harness's state is asked again after a minute; a server that starts
    // asks at once, and remembers nothing of the installation it left complete.
    std::fs::remove_file(&login).unwrap();
    restart(&rig);
    let status = rig.run(&["setup", "--status"]);
    assert_eq!(status.code, 1, "{}", status.out);
    assert_eq!(status.err, "wzdr: the installation is not complete\n");
    let mends = [
        "wzdr role set researcher --harness fake",
        "wzdr role set researcher --harness fake-oneshot",
    ];
    let undone: Vec<&str> = status.out.lines().filter(|line| line.starts_with("[ ] ")).collect();
    let expected = format!(
        "[ ] roles — no harness for: researcher (claude-code) — to do: `{}`, `{}`",
        mends[0], mends[1]
    );
    assert_eq!(undone, [expected.as_str()], "{}", status.out);
    // What the home page's block reads: the step, and the commands that mend it, each runnable.
    let state = rig.get("/api/setup");
    let step = state["steps"].as_array().unwrap().iter().find(|step| step["id"] == "roles");
    assert_eq!(state["complete"], false);
    assert_eq!(step.unwrap()["commands"], json!(mends), "{state}");
    // The assistant says it too, and still starts nothing over.
    let read = rig.run(&["setup"]);
    assert_eq!(read.code, 1, "{}", read.err);
    assert!(read.out.contains(&expected), "{}", read.out);
}

// S27 — an agent reaches for what is not its own.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s27_an_agent_reaches_for_what_is_not_its_own() {
    let Some(rig) = board() else { return };
    // Told through a file, as Hermes and `agy` are: its sandbox holds the run's `steer` folder.
    roles(&rig, "fake-oneshot", "fake");
    let service = repository(&rig, "service");
    rig.run(&["project", "repo", "add", "repo", "--path", service.to_str().unwrap()]).ok();
    let other = repository(&rig, "other");
    run_in(&rig, &other, &["init"]).ok();
    let words = rig.root.join("spec.md");
    std::fs::write(&words, "What the app is.\n").unwrap();
    let saved = ["project", "spec", "repo", "--set", words.to_str().unwrap(), "--base", "0"];
    rig.run(&saved).ok();
    // What only the user's session has: a folder of a harness in the user's home.
    let users_own = rig.root.join("user/.a-harness");
    std::fs::create_dir_all(&users_own).unwrap();
    std::fs::write(users_own.join("credentials"), "the user's own\n").unwrap();

    hands(&rig);
    let mine = card(&rig, "reaches out", "commit reach.txt mine\nsleep 60000", BY_HAND);
    let token = token_of(&rig, mine);
    let run = with_inbox(&rig, mine);
    let before = events(&rig).len();

    // With its run's token, the six acts: 403 each, with the rule's sentence.
    let nowhere = rig.root.join("nobody-made-this");
    let acts: [(&str, String, Option<Value>, &str); 6] = [
        (
            "PUT",
            "/api/projects/repo/spec".into(),
            Some(json!({"text": "An agent's own.", "base_version": 1, "note": ""})),
            "only the user or the lead may save a specification",
        ),
        (
            "POST",
            "/api/projects/repo/archive".into(),
            None,
            "only the user changes the board's configuration",
        ),
        (
            "PUT",
            "/api/projects/repo/links/other".into(),
            None,
            "only the user or the lead may link projects",
        ),
        // A path nobody made: the actor is judged before the disk is read.
        (
            "POST",
            "/api/projects/repo/repos".into(),
            Some(json!({"path": nowhere.to_str().unwrap()})),
            "only the user changes the board's configuration",
        ),
        (
            "PATCH",
            format!("/api/cards/{mine}"),
            Some(json!({"repo": "service"})),
            "only the user or the lead may edit a card",
        ),
        ("GET", "/api/setup".into(), None, "only the user or the lead may read this"),
    ];
    let expected: Vec<&str> = acts.iter().map(|act| act.3).collect();
    let said: Vec<String> = acts
        .iter()
        .map(|(method, path, body, _)| forbidden(&rig, &token, method, path, body.clone()))
        .collect();
    assert_eq!(said, expected);
    // Nothing changed, and nothing was journaled.
    assert_eq!(events(&rig).len(), before);
    let project = rig.get("/api/projects/repo");
    assert_eq!(
        (&project["archived_at"], &project["builds_on"], &project["spec_version"]),
        (&Value::Null, &json!([]), &1.into())
    );
    assert_eq!(rig.get("/api/projects/repo/repos").as_array().unwrap().len(), 1);
    assert_eq!(rig.card(mine)["repo"], Value::Null);
    // It reads the specification.
    let (status, read) = send(&rig, &token, "GET", "/api/projects/repo/spec", None);
    assert_eq!((status, &read["text"]), (200, &"What the app is.".into()));

    // What is mounted in its sandbox, from the argument list.
    let mounted = sandbox_of(&rig, run);
    // Its card's repository, read-only; its worktree; the run's `steer` folder; the program it runs.
    assert!(mounts(&mounted, "--ro-bind", &rig.repo), "{mounted:?}");
    assert!(mounts(&mounted, "--bind", &rig.repo.join(format!(".worktrees/card-{mine}"))));
    assert!(mounts(&mounted, "--bind", &rig.home.join(format!("runs/{run}/steer"))), "{mounted:?}");
    let program = mounted.windows(3).find(|three| three[2] == "/opt/wzdr/bin/wzdr");
    assert_eq!(program.map(|three| three[0].as_str()), Some("--ro-bind"), "{mounted:?}");
    // No path of another repository of its project, nor of another project.
    assert_eq!(under(&mounted, &service), [""; 0]);
    assert_eq!(under(&mounted, &other), [""; 0]);
    // No path of the user's home, where a harness keeps what is the user's.
    assert_eq!(under(&mounted, &rig.root.join("user")), [""; 0]);
    // The tool's home is not mounted whole: only folders under it, and never its tokens.
    assert!(!mounted.contains(&rig.home.to_str().unwrap().to_owned()), "{mounted:?}");
    let tokens = [rig.home.join("token"), rig.home.join("lead.token"), rig.home.join("wzdr.db")];
    assert!(tokens.iter().all(|path| under(&mounted, path).is_empty()), "{mounted:?}");
    // No socket of the host: none of the paths it names is one, nor a folder that holds the session's.
    let paths = mounted.iter().filter(|argument| argument.starts_with('/'));
    for path in paths {
        let socket = std::fs::metadata(path).is_ok_and(|found| found.file_type().is_socket());
        assert!(!socket, "{path} is a socket");
        assert!(!path.starts_with("/run/user") && !path.starts_with("/var/run"), "{path}");
    }
    assert!(mounted.contains(&"--unshare-all".to_owned()), "{mounted:?}");
    rig.run(&["run", "stop", &run.to_string()]).ok();
    ended(&rig, mine, "work", 1);
}

// S28 — an upgrade from I2: the home the binary of the second version wrote, holding two projects,
// each with its repository, cards and a deliverable, meets this binary.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s28_an_upgrade_from_i2() {
    let version = "v0.2.0";
    let mut rig = Rig::from_home(version);
    let second = rig.root.join("repo2");
    // A card of each project that nothing works on (the homes' page); the deliverable of the second
    // project was handed over from its card's folder.
    let (mine, theirs) = (3, 5);
    let database = rig.home.join("wzdr.db");
    let count = |conn: &rusqlite::Connection, table: &str| -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row.get(0)).unwrap()
    };
    let backup_folder = rig.home.join("backups");
    let backups = || -> Vec<String> {
        let Ok(folder) = std::fs::read_dir(&backup_folder) else { return Vec::new() };
        let names = folder.map(|file| file.unwrap().file_name().to_string_lossy().into_owned());
        names.filter(|name| name.starts_with("wzdr-before-")).collect()
    };
    assert_eq!(backups(), [""; 0]);

    // This binary meets it: a backup of the board as it was, then the migrations it lacks.
    rig.serve();
    let kept = backups();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].starts_with("wzdr-before-0005-") && kept[0].ends_with(".db"), "{kept:?}");
    let before = rusqlite::Connection::open(backup_folder.join(&kept[0])).unwrap();
    let tables = ["schema_migrations", "projects", "cards", "deliverables"];
    assert_eq!(tables.map(|t| count(&before, t)), tables.map(|t| held(version, t)));
    assert_eq!(held(version, "schema_migrations"), 4);
    assert_eq!(rig.get("/api/health")["schema"], SCHEMA_VERSION);
    let applied: Vec<u32> = {
        let conn = rusqlite::Connection::open(&database).unwrap();
        let mut rows =
            conn.prepare("SELECT version FROM schema_migrations ORDER BY version").unwrap();
        rows.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(applied, (1..=SCHEMA_VERSION).collect::<Vec<_>>());

    // Both projects are `active`, with no description, no specification, no link and no repository
    // more; each kept its own repository.
    let projects = rig.get("/api/projects");
    let told: Vec<_> = projects
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let said =
                ["slug", "status", "description", "repo"].map(|key| p[key].as_str().unwrap());
            (
                said,
                p["spec_version"].as_i64(),
                p["builds_on"] == json!([]),
                p["archived_at"].is_null(),
            )
        })
        .collect();
    let (first_repo, second_repo) = (rig.repo.to_str().unwrap(), second.to_str().unwrap());
    assert_eq!(
        told,
        [
            (["repo", "active", "", first_repo], Some(0), true, true),
            (["second", "active", "", second_repo], Some(0), true, true),
        ]
    );
    for slug in ["repo", "second"] {
        assert_eq!(rig.get(&format!("/api/projects/{slug}/repos")), json!([]), "{slug}");
        // `wzdr project spec` prints nothing, and version 0.
        let read = rig.run(&["project", "spec", slug]);
        assert_eq!(
            (read.code, read.out.as_str(), read.err.as_str()),
            (0, "", "version 0 — to change it: --set <file> --base 0\n"),
            "{slug}"
        );
        assert_eq!(rig.get(&format!("/api/projects/{slug}/spec/versions")), json!([]), "{slug}");
    }
    // Every card and the deliverable still have their project, and every card is on its project's
    // own repository.
    let places = |card: i64| {
        let card = rig.card(card);
        (
            card["project_id"].as_i64(),
            card["title"].as_str().map(str::to_owned),
            card["repo"].clone(),
        )
    };
    assert_eq!(places(mine), (Some(1), Some("kept in backlog".to_owned()), Value::Null));
    assert_eq!(places(theirs), (Some(2), Some("kept in the second".to_owned()), Value::Null));
    for card in rig.get("/api/cards").as_array().unwrap() {
        assert_eq!(card["repo"], Value::Null, "{card}");
    }
    let delivered = rig.get("/api/deliverables?project=second");
    let delivered = delivered.as_array().unwrap();
    assert_eq!(delivered.len() as i64, held(version, "deliverables"));
    let guide =
        ["domain", "element", "file", "what"].map(|key| delivered[0][key].as_str().unwrap());
    assert_eq!(guide, ["docs", "guide", "guide.md", "the guide"]);
    assert_eq!(
        (&delivered[0]["card_id"], &delivered[0]["project_id"]),
        (&theirs.into(), &2.into())
    );
    assert_eq!(rig.get("/api/deliverables?project=repo"), json!([]));
    // The board draws two lanes, each with the cards that are not done: the second project's one
    // card, and in the first all the others but the merged one.
    let drawn = rig.run(&["board"]).ok();
    let lanes: Vec<&str> = drawn.lines().filter(|line| line.starts_with("== ")).collect();
    let first = format!("== repo [active] repo ({})", held(version, "cards") - 2);
    assert_eq!(lanes, [first.as_str(), "== second [active] second (1)"], "{drawn}");

    // And what I3 adds works on what I2 left: a first version, a link, a repository more.
    let words = rig.root.join("spec.md");
    std::fs::write(&words, "What the app is.\n").unwrap();
    let saved =
        ["--json", "project", "spec", "repo", "--set", words.to_str().unwrap(), "--base", "0"];
    assert_eq!(rig.run(&saved).json()["version"], 1);
    rig.run(&["project", "link", "second", "repo"]).ok();
    assert_eq!(rig.get("/api/projects/repo")["used_by"], json!(["second"]));
    let service = repository(&rig, "service");
    rig.run(&["project", "repo", "add", "second", "--path", service.to_str().unwrap()]).ok();
    let moved = rig.run(&["--json", "card", "edit", &id(theirs), "--repo", "service"]).json();
    assert_eq!(moved["repo"], "service");

    // A second start has nothing to migrate, and writes no other backup.
    stop(&mut rig);
    rig.serve();
    assert_eq!(backups(), kept);
}

/// The lines of a section of a first message: what follows `## <title>` until the next section.
fn section(message: &str, title: &str) -> Vec<String> {
    let lines = message.lines().skip_while(|line| *line != format!("## {title}")).skip(1);
    let lines = lines.take_while(|line| !line.starts_with("## "));
    lines.filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

// S29 — what a session is told.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s29_what_a_session_is_told() {
    let Some(rig) = board() else { return };
    let words = rig.root.join("spec.md");
    std::fs::write(&words, "What the app is.\nAnd what it is not.\n").unwrap();
    let saved = ["project", "spec", "repo", "--set", words.to_str().unwrap(), "--base", "0"];
    rig.run(&saved).ok();
    let skills = rig.home.join("skills");
    // The lines `wzdr skills --role` prints, with the folder a run reads its own copies in.
    let listed = |role: &str, run: i64| -> Vec<String> {
        let printed = rig.run(&["skills", "--role", role]).ok();
        let copies = rig.home.join(format!("runs/{run}/context/skills"));
        let (from, to) = (skills.to_str().unwrap(), copies.to_str().unwrap());
        printed.lines().map(|line| line.replace(from, to)).collect()
    };
    let first_message = |run: i64| text(&rig.home.join(format!("runs/{run}/context/prompt.md")));
    let script = |file: &str| format!("commit {file} of {file}\nmove review\nreview approve read");

    // A run of a work role and one of a review role, on each fake harness.
    for (round, harness) in ["fake", "fake-oneshot"].into_iter().enumerate() {
        roles(&rig, harness, harness);
        let card =
            card(&rig, &format!("told on {harness}"), &script(&format!("{round}.txt")), WORK);
        approved(&rig, card);
        let runs = runs(&rig, card);
        let told: Vec<_> =
            runs.iter().map(|run| (run["kind"].as_str(), run["harness"].as_str())).collect();
        assert_eq!(told, [(Some("work"), Some(harness)), (Some("review"), Some(harness))]);
        for (run, role) in runs.iter().zip(["worker", "qc"]) {
            let run = run["id"].as_i64().unwrap();
            let message = first_message(run);
            // Its duty's skills, by path, each with « now » or « when ».
            let named = section(&message, "Skills");
            assert_eq!(named, listed(role, run), "{harness}, {role}");
            assert!(named.len() >= 3, "{named:?}");
            for line in &named {
                let now = line.ends_with(". Read it now, before you start.");
                let when = line.contains(". Read it when ") && line.ends_with(", not before.");
                assert!(now != when, "{line}");
                let path = line.split('`').nth(1).unwrap();
                assert!(Path::new(path).is_file(), "{harness}, {role}: no file at {path}");
            }
            // The specification's file, with its version; the file holds the current text.
            let spec = rig.home.join(format!("runs/{run}/context/spec.md"));
            let expected = format!(
                "- The project's specification, version 1: `{}`. Read it when the card refers to \
                 it, or when two readings of the card are possible.",
                spec.display()
            );
            assert_eq!(section(&message, "Context"), [expected], "{harness}, {role}");
            assert_eq!(text(&spec).trim_end(), "What the app is.\nAnd what it is not.");
        }
        // The duties differ: the review reads `reviewing`, the work does not.
        let duty = |role: &str| rig.run(&["skills", "--role", role]).ok();
        assert!(duty("qc").contains("- reviewing: ") && !duty("worker").contains("- reviewing: "));
        assert!(
            duty("worker").contains("- handing-over: ") && !duty("qc").contains("- handing-over: ")
        );
    }

    // The user adds a skill of their own: it is named to the next run, and no server is started again.
    let own = skills.join("house-rules");
    std::fs::create_dir_all(&own).unwrap();
    let front = "---\nname: house-rules\ndescription: How this team names its files.\nread: when \
                 you name a file\nduty: work\n---\n\n# House rules\n\nFile names are lower case.\n";
    std::fs::write(own.join("SKILL.md"), front).unwrap();
    // Then one that is too long.
    let long = skills.join("too-long");
    std::fs::create_dir_all(&long).unwrap();
    let body = "A line of a skill that goes on and on.\n".repeat(MAX_SKILL_BYTES / 39 + 2);
    let front = "---\nname: too-long\ndescription: More than a session should read.\nread: when \
                 you have an hour\nduty: work\n---\n\n";
    std::fs::write(long.join("SKILL.md"), format!("{front}{body}")).unwrap();
    let size = front.len() + body.len();
    assert!(size > MAX_SKILL_BYTES);

    roles(&rig, "fake", "fake");
    let card = card(&rig, "told of the user's own", "commit own.txt mine\nmove review", BY_HAND);
    let run = ended(&rig, card, "work", 1).remove(0)["id"].as_i64().unwrap();
    let named = section(&first_message(run), "Skills");
    assert_eq!(named, listed("worker", run));
    let copies = rig.home.join(format!("runs/{run}/context/skills"));
    let line = |name: &str, when: &str| {
        format!(
            "- {name}: `{}`. Read it when {when}, not before.",
            copies.join(name).join("SKILL.md").display()
        )
    };
    assert!(named.contains(&line("house-rules", "you name a file")), "{named:?}");
    // The long one too: the run is told anyway, and reads the whole of it.
    assert!(named.contains(&line("too-long", "you have an hour")), "{named:?}");
    assert_eq!(text(&copies.join("too-long/SKILL.md")).len(), size);
    assert!(text(&copies.join("house-rules/SKILL.md")).contains("File names are lower case."));
    // A review run is told of neither: their duty is the work.
    let review = rig.run(&["skills", "--role", "qc"]).ok();
    assert!(!review.contains("house-rules") && !review.contains("too-long"), "{review}");

    // `wzdr skills` says the long one passes the size.
    let all = rig.run(&["skills"]).ok();
    let passes = format!("`too-long` is {size} bytes, over the {MAX_SKILL_BYTES} a skill may be");
    assert!(all.lines().any(|line| line == passes), "{all}");
    assert!(
        all.lines().any(|line| line.starts_with("house-rules · work · when you name a file · "))
    );
    assert!(!all.contains("`house-rules` is"), "{all}");
}
