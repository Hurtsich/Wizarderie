//! The twelve hostile scenarios of the review focus of increment I4 (its plan, §18), S30 to S41,
//! played by `make e2e` on the release binary: `wzdr serve`, the real sandbox, the merge queue, and
//! the fake harnesses in place of a model. They follow the ten of `e2e_org.rs`.
//!
//! What stands in for what neither fake can do, and each test says where:
//! - **a harness that gives a cost, and one that has a status command**, are scripts named in
//!   `config.toml`, which print the lines the real adapters read (S31, S34): the parsers, the
//!   sandbox and the supervisor are the product's;
//! - **a sandbox that stops working** is a `bwrap` found first on the server's `PATH`, which refuses
//!   while a file says so (S32);
//! - **the witness that nothing was probed** is a `git` found first on the server's `PATH`, which
//!   counts the calls of `git --version`, that the diagnostic alone makes (S33);
//! - **an agent's own hands** are a `post-commit` hook that leaves the run's token where the test
//!   reads it (S33, S39);
//! - **a forge** is a bare repository of the test and a script (S39). No test reaches a real one.
//!
//! S38 shortens the grace of a hand-over, which is five minutes on a user's server: a switch that only
//! the harness of the tests turns on. S32, S36 and S37 are also played in the page (`app/e2e/scenarios-ops.spec.ts`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use support::{HOMES, Ran, Rig, git, held, sandbox, wait, write_executable};
use wzdr_core::config::CONFIG_VERSION;
use wzdr_core::dispatch::{ERRORS_TO_SUSPEND, TRIAL_MARGIN_MS};
use wzdr_engine::{STOP_GRACE_MS, forge};
use wzdr_harness::{agy, claude, hermes, steer};
use wzdr_store::SCHEMA_VERSION;

/// The rig's own, which `support` keeps to itself: no harness of the machine's user is on it.
const PATH: &str = "/usr/local/bin:/usr/bin:/bin";
/// The six routes of the operations: the five projections and the configuration.
const OPERATIONS: [&str; 6] = [
    "/api/ops/harnesses",
    "/api/ops/incidents",
    "/api/ops/consumption",
    "/api/ops/performance",
    "/api/ops/diagnostic",
    "/api/config",
];
/// Reviewed by the test, as the user.
const BY_HAND: &[&str] = &["--reviewer", "user", "--status", "todo"];

// ---- the board ---------------------------------------------------------------------------------

/// A board whose worker and reviewer are the fake agent, sandboxed as the seeded roles say; `None`
/// where no sandbox runs.
fn board() -> Option<Rig> {
    if !sandbox() {
        return None;
    }
    let rig = Rig::with_project();
    role(&rig, "worker", &["--harness", "fake"]);
    role(&rig, "qc", &["--harness", "fake"]);
    Some(rig)
}

fn role(rig: &Rig, name: &str, more: &[&str]) {
    rig.run(&[&["role", "set", name][..], more].concat()).ok();
}

/// The server started away from the test, with `<root>/bin` first on its `PATH`.
fn serve_with_bin(rig: &Rig) {
    let mut command = rig.command(&["serve", "--detach", "--port", "0"]);
    command.env("PATH", format!("{}:{PATH}", rig.root.join("bin").display()));
    Ran::from(command.output().unwrap()).ok();
}

/// A program put first on that `PATH`.
fn program(rig: &Rig, name: &str, body: &str) -> PathBuf {
    let folder = rig.root.join("bin");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    write_executable(&path, body);
    path
}

/// More of `config.toml`, before the server starts.
fn configure(rig: &Rig, more: &str) {
    std::fs::create_dir_all(&rig.home).unwrap();
    let text = format!("config_version = {CONFIG_VERSION}\n\n{more}");
    std::fs::write(rig.home.join("config.toml"), text).unwrap();
}

fn stop(rig: &Rig) {
    rig.run(&["stop"]).ok();
}

/// A card of the worker whose description is `script`; `more` are flags of `card create`.
fn card_in(rig: &Rig, project: &str, title: &str, script: &str, more: &[&str]) -> i64 {
    let description = format!("fake:\n{script}\n");
    let made = ["--json", "card", "create", title, "-d", &description, "--project", project];
    let made = [&made[..], &["--assignee", "worker"], more].concat();
    rig.run(&made).json()["id"].as_i64().unwrap()
}

fn card(rig: &Rig, title: &str, script: &str, more: &[&str]) -> i64 {
    card_in(rig, "repo", title, script, more)
}

fn id(number: i64) -> String {
    number.to_string()
}

/// Polls for longer than `support::wait` does, for what the product itself makes wait.
fn within<T>(limit: Duration, what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn until(rig: &Rig, card: i64, what: &str, met: impl Fn(&Value) -> bool) -> Value {
    wait(what, || Some(rig.card(card)).filter(&met))
}

fn merged(rig: &Rig, card: i64) -> Value {
    until(rig, card, "the merge", |card| !card["merged_sha"].is_null())
}

/// The runs of a card, oldest first.
fn runs(rig: &Rig, card: i64) -> Vec<Value> {
    let mut runs = rig.get(&format!("/api/cards/{card}/runs")).as_array().unwrap().clone();
    runs.sort_by_key(|run| run["id"].as_i64());
    runs
}

/// The run number `n` of the card (from 1), once it said its session's name.
fn started(rig: &Rig, card: i64, n: usize) -> Value {
    wait("the run's session", || {
        runs(rig, card).into_iter().nth(n - 1).filter(|run| !run["session"].is_null())
    })
}

/// The same, once it is over.
fn ended(rig: &Rig, card: i64, n: usize) -> Value {
    wait("the run's end", || {
        runs(rig, card).into_iter().nth(n - 1).filter(|run| !run["ended_at"].is_null())
    })
}

/// `(kind, outcome, cause)`.
fn end(run: &Value) -> (&str, &str, &str) {
    let word = |name: &str| run[name].as_str().unwrap_or("");
    (word("kind"), word("outcome"), word("cause"))
}

fn number(run: &Value) -> i64 {
    run["id"].as_i64().unwrap()
}

fn why(rig: &Rig, card: i64) -> Value {
    rig.get(&format!("/api/cards/{card}/why"))["why"].clone()
}

fn waits_for(rig: &Rig, card: i64, code: &str) -> Value {
    wait(&format!("the card to wait for `{code}`"), || {
        Some(why(rig, card)).filter(|why| why["code"] == code)
    })
}

/// The events of that kind, oldest first.
fn of_kind(rig: &Rig, kind: &str) -> Vec<Value> {
    let page = rig.get(&format!("/api/events?limit=1000&kind={kind}"));
    let mut events = page.as_array().unwrap().clone();
    events.reverse();
    events
}

fn lead(rig: &Rig, args: &[&str]) -> Ran {
    rig.run_as(&rig.lead_token(), args)
}

/// The work approved by the user and validated.
fn validate(rig: &Rig, card: i64) {
    until(rig, card, "the card in review", |card| card["status"] == "review");
    wait("the end of its work", || {
        runs(rig, card).iter().all(|run| !run["ended_at"].is_null()).then_some(())
    });
    rig.run(&["card", "review", &id(card), "approve", "-m", "read"]).ok();
    rig.run(&["card", "move", &id(card), "done"]).ok();
}

/// One call of the API with that token: the status and the body.
fn send(rig: &Rig, token: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().http_status_as_error(false).proxy(None).build().into();
    let url = format!("{}{path}", rig.url());
    let bearer = format!("Bearer {token}");
    let sent = match (method, body) {
        ("GET", None) => agent.get(&url).header("Authorization", &bearer).call(),
        ("PUT", Some(body)) => agent.put(&url).header("Authorization", &bearer).send_json(body),
        ("PATCH", Some(body)) => agent.patch(&url).header("Authorization", &bearer).send_json(body),
        other => panic!("no such call in this suite: {other:?}"),
    };
    let mut response = sent.unwrap();
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn sentence(reply: &Value) -> &str {
    reply["error"]["message"].as_str().unwrap_or_else(|| panic!("no sentence: {reply}"))
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path).unwrap_or_default().lines().map(str::to_owned).collect()
}

fn subjects(repo: &Path, range: &str) -> Vec<String> {
    git(repo, &["log", "--format=%s", range]).lines().map(str::to_owned).collect()
}

/// The names of a folder's files.
fn names(folder: &Path) -> BTreeSet<String> {
    let Ok(entries) = std::fs::read_dir(folder) else { return BTreeSet::new() };
    entries.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect()
}

/// The files of the backups' folder whose name starts so.
fn backups(rig: &Rig, start: &str) -> Vec<PathBuf> {
    let folder = rig.home.join("backups");
    let kept = names(&folder).into_iter().filter(|name| name.starts_with(start));
    kept.map(|name| folder.join(name)).collect()
}

fn read_only(database: &Path) -> rusqlite::Connection {
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY;
    rusqlite::Connection::open_with_flags(database, flags).unwrap()
}

fn count(database: &Path, table: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table}");
    read_only(database).query_row(&sql, [], |row| row.get(0)).unwrap()
}

/// The agent's own hands: a `post-commit` hook of the repository, which the fake agent's `git commit`
/// runs inside its sandbox. It leaves the run's token in the card's work folder.
fn hands(rig: &Rig) {
    let hook = format!(
        "#!/bin/sh\nwork=$(ls -d '{home}'/projects/repo/work/\"$WZDR_CARD\"-*)\n\
         printf '%s' \"$WZDR_TOKEN\" > \"$work/token\"\n",
        home = rig.home.display(),
    );
    write_executable(&rig.repo.join(".git/hooks/post-commit"), &hook);
}

/// The token of the card's run, once its hook has left it.
fn token_of(rig: &Rig, card: i64) -> String {
    let folder = rig.home.join("projects/repo/work");
    let prefix = format!("{card}-");
    wait("the run's token", || {
        let work = names(&folder).into_iter().find(|name| name.starts_with(&prefix))?;
        let token = std::fs::read_to_string(folder.join(work).join("token")).ok()?;
        (token.len() == 64).then_some(token)
    })
}

/// Whether a process of that run is left on the machine: each of its sandbox names its folder.
fn left_running(rig: &Rig, run: i64) -> bool {
    let out = Command::new("ps").args(["-A", "-ww", "-o", "args="]).output().unwrap();
    let mark = format!("{}/", rig.home.join(format!("runs/{run}")).display());
    String::from_utf8_lossy(&out.stdout).contains(&mark)
}

/// A repository more with one commit, beside the rig's own, registered as the project `name`.
fn project(rig: &Rig, name: &str) -> PathBuf {
    let repo = rig.root.join(name);
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@wzdr.invalid"]);
    std::fs::write(repo.join("README.md"), format!("{name}\n")).unwrap();
    git(&repo, &["add", "README.md"]);
    git(&repo, &["commit", "-qm", "start"]);
    let mut command = rig.command(&["init"]);
    command.current_dir(&repo);
    Ran::from(command.output().unwrap()).ok();
    repo
}

/// A bare copy of the repository, set as its `origin`, up to date.
fn origin(rig: &Rig, repo: &Path, name: &str) -> PathBuf {
    let remote = rig.root.join(name);
    let (from, to) = (repo.to_str().unwrap(), remote.to_str().unwrap());
    git(&rig.root, &["clone", "-q", "--bare", from, to]);
    git(repo, &["remote", "add", "origin", to]);
    git(repo, &["fetch", "-q", "origin"]);
    remote
}

// ---- S30 ---------------------------------------------------------------------------------------

/// Every home the earlier versions wrote, oldest first: a version more is a folder more.
fn versions() -> Vec<String> {
    let versions: Vec<String> =
        names(Path::new(HOMES)).into_iter().filter(|name| name.starts_with('v')).collect();
    assert!(versions.len() >= 3, "{versions:?}");
    versions
}

/// The card a run was working on when the server of the home was stopped, and that run
/// (`fixtures/homes/README.md`).
const AT_WORK: i64 = 6;
const STOPPED_RUN: i64 = 7;

// S30 — an upgrade from each of the three versions, with a run at work.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s30_an_upgrade_from_each_version_with_a_run_at_work() {
    if !sandbox() {
        return;
    }
    for version in versions() {
        // No fixture holds a token or a path.
        let dump = text(&Path::new(HOMES).join(&version).join("db.sql"));
        assert!(!dump.contains("INSERT INTO \"tokens\"") && !dump.contains("INSERT INTO tokens"));
        assert!(!dump.contains("/home/") && !dump.contains("/tmp/"), "{version} names a path");

        let mut rig = Rig::from_home(&version);
        rig.serve();
        let database = rig.home.join("wzdr.db");

        // One backup before the first pending migration — none when none is pending —, which holds the
        // board as its binary left it.
        let kept = backups(&rig, "wzdr-before-");
        let pending = held(&version, "schema_migrations") < i64::from(SCHEMA_VERSION);
        assert_eq!(kept.len(), usize::from(pending), "{version}: {kept:?}");
        for backup in &kept {
            for table in ["schema_migrations", "cards", "runs", "events"] {
                assert_eq!(count(backup, table), held(&version, table), "{version}: {table}");
            }
        }
        assert_eq!(rig.get("/api/health")["schema"], SCHEMA_VERSION);

        // The card at work is launched again, in the session of the run the stop had ended.
        let runs_of = runs(&rig, AT_WORK);
        assert_eq!(number(&runs_of[0]), STOPPED_RUN, "{version}");
        assert_eq!(end(&runs_of[0]), ("work", "stopped", "server_shutdown"));
        let again = started(&rig, AT_WORK, 2);
        assert_eq!(again["resumed_from"], STOPPED_RUN, "{version}: {again}");
        assert_eq!(again["session"], runs_of[0]["session"], "{version}: {again}");

        // Everything is read: each card, run, comment, request and deliverable the page of the homes
        // counts, and the journal back to its first event. The run launched just now is one more.
        let read = |path: &str| rig.get(path).as_array().unwrap().len() as i64;
        assert_eq!(read("/api/cards"), held(&version, "cards"), "{version}");
        assert_eq!(count(&database, "runs"), held(&version, "runs") + 1, "{version}");
        let comments: i64 = (1..=held(&version, "cards"))
            .map(|card| read(&format!("/api/cards/{card}/comments")))
            .sum();
        assert_eq!(comments, held(&version, "comments"), "{version}");
        for request in 1..=held(&version, "requests") {
            assert_eq!(rig.get(&format!("/api/requests/{request}"))["id"], request, "{version}");
        }
        let delivered =
            read("/api/deliverables?project=repo") + read("/api/deliverables?project=second");
        assert_eq!(delivered, held(&version, "deliverables"), "{version}");
        let old = held(&version, "events");
        let journal = rig.get(&format!("/api/events?limit=1000&before={}", old + 1));
        let journal = journal.as_array().unwrap();
        assert_eq!((journal.len() as i64, &journal[journal.len() - 1]["id"]), (old, &1.into()));

        // The pages of this version answer on that board: a run of an earlier one gave no cost of its
        // own that the page would make up.
        for path in OPERATIONS {
            let (status, page) = send(&rig, &rig.token(), "GET", path, None);
            assert_eq!(status, 200, "{version} {path}: {page}");
        }
        let failing: Vec<String> = rig.get("/api/ops/diagnostic")["checks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|check| check["state"] == "failing")
            // The researcher's harness is the real one, which this rig does not have.
            .filter(|check| check["id"] != "harness:claude-code")
            .map(Value::to_string)
            .collect();
        assert_eq!(failing, [""; 0], "{version}");
        let open = rig.get("/api/ops/incidents")["open"].clone();
        assert_eq!(open, json!([]), "{version}: an upgrade opens no incident");

        // The skill the user had edited is as it was, with the text of this version beside it when it
        // is another one than that version offered.
        let skill = rig.home.join("skills/board/SKILL.md");
        let edited = text(&Path::new(HOMES).join(&version).join("skills/board/SKILL.md"));
        assert!(text(&skill) == edited && edited.ends_with("My own note.\n"), "{version}");
        let sum = |folder: &Path| -> Value {
            let manifest: Value =
                serde_json::from_str(&text(&folder.join("manifest.json"))).unwrap();
            manifest["files"]["board/SKILL.md"].clone()
        };
        let newer =
            sum(&Path::new(HOMES).join(&version).join("skills")) != sum(&rig.home.join("skills"));
        let beside = skill.with_extension("md.new");
        assert_eq!(beside.exists(), newer, "{version}: the new text beside the edited one");
        let offered = concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills/board/SKILL.md");
        assert!(!newer || text(&beside) == text(Path::new(offered)), "{version}");

        // A card made after the upgrade merges.
        let script = "commit after.txt after the upgrade\nmove review\nreview approve read";
        let made =
            card(&rig, "after the upgrade", script, &["--reviewer", "qc", "--status", "todo"]);
        until(&rig, made, "the approval", |card| card["review_state"] == "approved");
        wait("the end of the review", || {
            runs(&rig, made).iter().all(|run| !run["ended_at"].is_null()).then_some(())
        });
        rig.run(&["card", "move", &id(made), "done"]).ok();
        merged(&rig, made);
        assert_eq!(subjects(&rig.repo, "main")[0], "after the upgrade", "{version}");

        // A second start migrates nothing and writes no backup more.
        stop(&rig);
        rig.server_mut().wait().unwrap();
        rig.serve();
        assert_eq!(backups(&rig, "wzdr-before-"), kept, "{version}: the second start");
        assert_eq!(rig.card(made)["merged_sha"], git(&rig.repo, &["rev-parse", "main"]));
    }
}

// ---- S31 ---------------------------------------------------------------------------------------

/// What `claude` prints, as the adapter reads it: a session whose total cost is the session's, never
/// the run's. The first two launches end a turn without handing over and stay; the third hands over.
/// It prints first whatever the file `lines` of its configuration folder holds.
const CLAUDE: &str = r#"#!/bin/sh
if [ "$1" = --version ]; then echo '2.0.0 (stub)'; exit 0; fi
session=
while [ $# -gt 0 ]; do
  case "$1" in --session-id|--resume) echo "$1" >> "$CLAUDE_CONFIG_DIR/flags"; session=$2; shift;; esac
  shift
done
printf '{"type":"system","subtype":"init","session_id":"%s"}\n' "$session"
cat "$CLAUDE_CONFIG_DIR/lines" 2>/dev/null
launch=$(wc -l < "$CLAUDE_CONFIG_DIR/flags")
case $launch in 1) total=0.10;; 2) total=0.25;; *) total=0.45;; esac
[ "$launch" -lt 3 ] || wzdr card move "$WZDR_CARD" review > /dev/null
printf '{"type":"result","num_turns":1,"is_error":false,"usage":{"input_tokens":100,"output_tokens":10},"total_cost_usd":%s}\n' "$total"
exec cat > /dev/null
"#;

/// A rig whose `claude-code` is that script, logged in; no server yet.
fn with_claude() -> Rig {
    let rig = Rig::bare();
    let claude = program(&rig, "claude", CLAUDE);
    configure(&rig, &format!("[harness.claude-code]\nprogram = \"{}\"\n", claude.display()));
    let state = rig.home.join(claude::STATE_DIR);
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join(".credentials.json"), "{}").unwrap();
    rig
}

/// Hermes as a tool's login cut before its end leaves it: installed, a configuration and a credential
/// in the tool's own home, and no word that the settings of a run were set.
fn hermes_without_settings(rig: &Rig) {
    let root = rig.root.join("hermes");
    let environment = root.join("installs/key/venv");
    std::fs::create_dir_all(environment.join("bin")).unwrap();
    std::fs::write(environment.join("bin/python"), "").unwrap();
    let facts = json!({"packages": {"venv": {"environment": environment}}});
    std::fs::write(root.join("installs/key/facts.json"), facts.to_string()).unwrap();
    let bootstrap = format!("import sys; sys.path.insert(0, '{}/code')", root.display());
    let words = json!(["python", "-I", "-c", bootstrap]);
    let hermes = program(
        rig,
        "hermes",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n--version) echo 'Hermes Agent v{}';;\n\
             --print-runtime-command) cat <<'END'\n{words}\nEND\n;;\nesac\n",
            hermes::MIN_VERSION
        ),
    );
    let home = rig.home.join(hermes::STATE_DIR).join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.yaml"), "model: made-up\n").unwrap();
    std::fs::write(home.join(".env"), "A_KEY=made-up\n").unwrap();
    let config = rig.home.join("config.toml");
    let more = format!("\n[harness.hermes]\nprogram = \"{}\"\n", hermes.display());
    std::fs::write(&config, text(&config) + &more).unwrap();
}

// S31 — figures that must not lie.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s31_figures_that_must_not_lie() {
    if !sandbox() {
        return;
    }
    let mut rig = with_claude();
    // Hermes is installed and logged in for the tool, and lacks the settings a run needs: a login cut
    // before its end, or made by an earlier version.
    hermes_without_settings(&rig);
    rig.serve();
    rig.run(&["init"]).ok();
    role(&rig, "worker", &["--harness", "claude-code"]);
    role(&rig, "qc", &["--harness", "fake"]);

    // Worked, stopped and resumed twice: one session, whose total is its own at each turn's end.
    let worked = card(&rig, "a session of three runs", "", BY_HAND);
    let mut costs = Vec::new();
    for n in 1..=3 {
        let run = started(&rig, worked, n);
        if n < 3 {
            // Its turn is over and it was told to hand over: its figures were read.
            wait("the nudge", || {
                let told = of_kind(&rig, "run.nudged");
                told.iter().any(|event| event["run_id"] == run["id"]).then_some(())
            });
            stop(&rig);
            rig.server_mut().wait().unwrap();
            rig.serve();
        }
        let run = ended(&rig, worked, n);
        let expected = match n {
            3 => ("work", "succeeded", "delivered"),
            _ => ("work", "stopped", "server_shutdown"),
        };
        assert_eq!(end(&run), expected, "{run}");
        costs.push(run["usage"]["cost_usd"].as_f64().unwrap());
    }
    let of_card = runs(&rig, worked);
    assert_eq!(of_card.len(), 3);
    assert!(of_card.iter().all(|run| run["session"] == of_card[0]["session"]), "{of_card:?}");
    let flags = lines(&rig.home.join(claude::STATE_DIR).join("flags"));
    assert_eq!(flags, ["--session-id", "--resume", "--resume"]);
    // Each run holds its own cost, and they add up to the session's, once.
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(close(costs[0], 0.10) && close(costs[1], 0.15) && close(costs[2], 0.20), "{costs:?}");
    let consumed = rig.get("/api/ops/consumption?days=1");
    let of = |page: &Value, harness: &str| -> Value {
        let all = page["harnesses"].as_array().unwrap();
        all.iter().find(|usage| usage["harness"] == harness).unwrap()["total"].clone()
    };
    let total = of(&consumed, "claude-code");
    assert!(close(total["cost_usd"].as_f64().unwrap(), 0.45), "{total}");
    assert_eq!((&total["runs"], &total["runs_without_cost"]), (&3.into(), &0.into()), "{total}");
    assert_eq!(total["input_tokens"], 300, "each process counts its own tokens");

    // A card frozen under its agent, then thawed: the run is stopped, and nobody's failure.
    role(&rig, "worker", &["--harness", "fake"]);
    let script = "commit half.txt half of it\nsleep 1500\nnext\nmove review";
    let frozen = card(&rig, "frozen under its agent", script, BY_HAND);
    started(&rig, frozen, 1);
    rig.run(&["card", "freeze", &id(frozen), "-m", "the plan changes"]).ok();
    let run = ended(&rig, frozen, 1);
    assert_eq!(end(&run), ("work", "stopped", "frozen"), "{run}");
    assert_eq!(why(&rig, frozen)["code"], "frozen");
    let incidents = rig.get("/api/ops/incidents");
    assert_eq!(incidents, json!({"open": [], "recent": []}), "a freeze is no incident");
    let cost_of_fake = of(&rig.get("/api/ops/consumption?days=1"), "fake");
    // The fake harness gives no cost: the page says that, and no zero.
    assert_eq!(
        (&cost_of_fake["cost_usd"], &cost_of_fake["runs_without_cost"]),
        (&Value::Null, &1.into())
    );
    rig.run(&["card", "unfreeze", &id(frozen)]).ok();
    let resumed = ended(&rig, frozen, 2);
    assert_eq!(end(&resumed), ("work", "succeeded", "delivered"), "{resumed}");
    assert_eq!((&resumed["session"], &resumed["resumed_from"]), (&run["session"], &run["id"]));

    // A message to a session that never takes it: queued, then said not delivered at the run's end.
    role(&rig, "worker", &["--harness", "fake-oneshot"]);
    let deaf = card(&rig, "never reads its messages", "sleep 60000", BY_HAND);
    let run = number(&started(&rig, deaf, 1));
    let inbox = rig.home.join(format!("runs/{run}")).join(steer::INBOX);
    wait("the run's inbox", || inbox.is_file().then_some(()));
    let sent = rig.run(&["--json", "run", "message", &id(run), "are you there?"]).json();
    assert_eq!((&sent["delivery"], &sent["delivered"]), (&"queued".into(), &false.into()));
    rig.run(&["run", "stop", &id(run)]).ok();
    ended(&rig, deaf, 1);
    let told: Vec<Value> =
        of_kind(&rig, "run.message").into_iter().filter(|event| event["run_id"] == run).collect();
    assert_eq!(told.len(), 2, "the message, then its fate: {told:?}");
    assert_eq!(told[0]["data"]["delivery"], "queued");
    assert_eq!(told[1]["data"], json!({"run": run, "comment_id": null, "delivered": false}));
    assert!(told.iter().all(|event| event["data"]["delivered"] == false), "{told:?}");

    // Hermes is not available, and the sheet says that its settings are missing and what sets them.
    let sheets = rig.get("/api/ops/harnesses");
    let sheet = sheets.as_array().unwrap().iter().find(|sheet| sheet["id"] == "hermes").unwrap();
    assert_eq!(
        (&sheet["available"], &sheet["reason"]["code"]),
        (&false.into(), &"not_configured".into()),
        "{sheet}"
    );
    assert!(sheet["detail"].as_str().unwrap().contains("lacks the settings"), "{sheet}");
    assert_eq!(sheet["login"], "wzdr harness login hermes", "{sheet}");
}

// ---- S32 ---------------------------------------------------------------------------------------

/// Where that program is on the machine: a stand-in of the same name hands over to it.
fn found(name: &str) -> PathBuf {
    let mut all = PATH.split(':').map(|folder| Path::new(folder).join(name));
    all.find(|path| path.is_file()).unwrap_or_else(|| panic!("no `{name}` on {PATH}"))
}

/// The kinds of the open incidents, in the order of the page.
fn open_kinds(rig: &Rig) -> Vec<String> {
    let page = rig.get("/api/ops/incidents");
    let open = page["open"].as_array().unwrap().iter();
    open.map(|incident| incident["kind"].as_str().unwrap().to_owned()).collect()
}

/// The open incident of that kind, once there is one.
fn incident(rig: &Rig, kind: &str) -> Value {
    wait(&format!("an incident `{kind}`"), || {
        let page = rig.get("/api/ops/incidents");
        page["open"].as_array().unwrap().iter().find(|open| open["kind"] == kind).cloned()
    })
}

// S32 — incidents open and close by themselves.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s32_incidents_open_and_close_by_themselves() {
    if !sandbox() {
        return;
    }
    let rig = Rig::bare();
    let broken = rig.root.join("sandbox-is-broken");
    let refusal = "setting up uid map: Permission denied";
    let stand_in = format!(
        "#!/bin/sh\nif [ -e '{}' ] && [ \"$1\" != --version ]; then echo 'bwrap: {refusal}' >&2; \
         exit 1; fi\nexec '{}' \"$@\"\n",
        broken.display(),
        found("bwrap").display()
    );
    program(&rig, "bwrap", &stand_in);
    serve_with_bin(&rig);
    rig.run(&["init"]).ok();
    role(&rig, "worker", &["--harness", "fake"]);
    role(&rig, "qc", &["--harness", "fake"]);
    role(&rig, "second", &["--duty", "work", "--harness", "fake-oneshot"]);
    assert_eq!(open_kinds(&rig), [""; 0]);

    // A card fails for good: its session ends, is told once, ends again, and never hands over.
    let failed = card(&rig, "never hands over", "comment I stop here\nnext\nmove review", BY_HAND);
    let open = incident(&rig, "run_failed");
    let lost = ended(&rig, failed, 1);
    assert_eq!(end(&lost), ("work", "failed", "no_delivery"));
    assert_eq!((&open["card"], &open["run"]), (&failed.into(), &lost["id"]), "{open}");
    assert_eq!(
        (&open["cause"], &open["why"]["code"]),
        (&"no_delivery".into(), &"already_ran".into())
    );

    // Another harness is held after three failures in a row.
    let crashed: Vec<i64> = (0..ERRORS_TO_SUSPEND)
        .map(|n| {
            let title = format!("its harness dies, {n}");
            let made = card(&rig, &title, "exit 7\nnext\nmove review", &["--reviewer", "user"]);
            rig.run(&["card", "edit", &id(made), "--assignee", "second"]).ok();
            rig.run(&["card", "move", &id(made), "todo"]).ok();
            made
        })
        .collect();
    let open = incident(&rig, "harness_suspended");
    assert_eq!(
        (&open["harness"], &open["cause"]),
        (&"fake-oneshot".into(), &"harness_error".into())
    );
    assert!(
        open["until"].as_i64() > open["since"].as_i64(),
        "it says when it is tried again: {open}"
    );

    // A harness reaches its limit, which resets a second later: a margin after it, a card is tried.
    let limited = card(&rig, "reaches the limit", "limit 1\nnext\nmove review", BY_HAND);
    let open = incident(&rig, "limit_reached");
    let run = ended(&rig, limited, 1);
    assert_eq!(end(&run), ("work", "failed", "harness_limit"));
    assert_eq!((&open["harness"], &open["cause"]), (&"fake".into(), &"harness_limit".into()));
    let lifts = open["until"].as_i64().unwrap();
    assert_eq!(lifts, run["reset_at"].as_i64().unwrap() + TRIAL_MARGIN_MS, "{open}");

    // The sandbox stops working while the server runs. A passed self-test is believed for fifteen
    // seconds: the page's own read after that finds the break, with no restart of the server.
    std::fs::write(&broken, "").unwrap();
    let open = incident(&rig, "sandbox_unavailable");
    assert!(open["detail"].as_str().unwrap().contains(refusal), "{open}");
    // Four incidents, each held by its cause.
    let four = ["run_failed", "limit_reached", "harness_suspended", "sandbox_unavailable"];
    assert_eq!(open_kinds(&rig), four);
    let database = read_only(&rig.home.join("wzdr.db"));
    let mut tables = database.prepare("SELECT name FROM sqlite_master").unwrap();
    let tables: Vec<String> =
        tables.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect();
    assert!(tables.iter().any(|name| name == "runs"), "{tables:?}");
    assert!(tables.iter().all(|name| !name.contains("incident")), "{tables:?}");
    let journal = rig.journal();
    assert!(journal.iter().all(|kind| !kind.contains("incident")), "{journal:?}");

    // Each ends with its cause. The harness, resumed by the user:
    rig.run(&["harness", "resume", "fake-oneshot"]).ok();
    assert_eq!(open_kinds(&rig), ["run_failed", "limit_reached", "sandbox_unavailable"]);
    // the card, given another try — which waits for the sandbox and the harness, not for a person:
    rig.run(&["card", "relaunch", &id(failed)]).ok();
    assert_eq!(open_kinds(&rig), ["limit_reached", "sandbox_unavailable"]);
    // the sandbox, tried again after a while, and the limit, a while after its reset. No call but
    // the page's own from here on.
    std::fs::remove_file(&broken).unwrap();
    let a_while = Duration::from_secs(120);
    within(a_while, "the end of the last incidents", || {
        let open = open_kinds(&rig);
        assert!(open.iter().all(|kind| four[1] == kind || four[3] == kind), "{open:?}");
        open.is_empty().then_some(())
    });
    // Every card went on by itself.
    for card in [&[failed, limited][..], &crashed].concat() {
        within(a_while, "the card in review", || {
            (rig.card(card)["status"] == "review").then_some(())
        });
    }
    assert_eq!(open_kinds(&rig), [""; 0]);

    // « Lately » still lists the run that failed, with the three of the other harness. The one that
    // met the limit is charged to nobody.
    let recent = rig.get("/api/ops/incidents")["recent"].clone();
    let recent: BTreeSet<i64> = recent.as_array().unwrap().iter().map(number).collect();
    let mut expected: BTreeSet<i64> =
        crashed.iter().map(|card| number(&runs(&rig, *card)[0])).collect();
    expected.insert(number(&lost));
    assert_eq!(recent, expected);
}

/// Not a scenario of the plan: found on a board of three thousand cards, where that page took seven
/// seconds, two calls of git for each card that waited for its merge.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn the_page_of_incidents_asks_git_nothing_of_each_card_that_waits() {
    let rig = Rig::bare();
    let asked = rig.root.join("git.asked");
    let stand_in = format!(
        "#!/bin/sh\necho asked >> '{}'\nexec '{}' \"$@\"\n",
        asked.display(),
        found("git").display()
    );
    program(&rig, "git", &stand_in);
    serve_with_bin(&rig);
    rig.run(&["init"]).ok();
    // Nothing merges: what is validated waits.
    rig.run(&["setting", "set", "dispatcher.paused", "on"]).ok();
    let validated = |more: i64| {
        for n in 0..more {
            let made = card(&rig, &format!("waits for its merge, {n}"), "", &[]);
            rig.run(&["card", "move", &id(made), "done"]).ok();
        }
    };
    // The fewest calls of some asks: a tick of the dispatcher may fall into one of them.
    let calls = || {
        let mut fewest = usize::MAX;
        for _ in 0..5 {
            let before = lines(&asked).len();
            rig.get("/api/ops/incidents");
            fewest = fewest.min(lines(&asked).len() - before);
        }
        fewest
    };
    validated(1);
    let of_one = calls();
    validated(9);
    assert_eq!(calls(), of_one, "calls of git with ten cards waiting, against one");
}

// ---- S33 ---------------------------------------------------------------------------------------

// S33 — an agent reaches for the operations.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s33_an_agent_reaches_for_the_operations() {
    if !sandbox() {
        return;
    }
    let rig = Rig::bare();
    let asked = rig.root.join("git.asked");
    let stand_in = format!(
        "#!/bin/sh\nfor word in \"$@\"; do [ \"$word\" != --version ] || echo asked >> '{}'; done\n\
         exec '{}' \"$@\"\n",
        asked.display(),
        found("git").display()
    );
    program(&rig, "git", &stand_in);
    serve_with_bin(&rig);
    rig.run(&["init"]).ok();
    role(&rig, "worker", &["--harness", "fake"]);
    hands(&rig);
    let worked = card(&rig, "reaches for more", "commit a.txt a\nsleep 60000", BY_HAND);
    let agent = token_of(&rig, worked);
    let before = lines(&asked).len();
    let journal = rig.journal();

    // The six routes, from that run's own token: the actor is judged before anything is looked at.
    for path in OPERATIONS {
        let (status, reply) = send(&rig, &agent, "GET", path, None);
        assert_eq!(
            (status, sentence(&reply)),
            (403, "only the user or the lead may read this"),
            "{path}"
        );
    }
    assert_eq!(lines(&asked).len(), before, "a refused token asked something of the machine");
    // The witness sees the same page when it is the user's.
    assert_eq!(send(&rig, &rig.token(), "GET", OPERATIONS[4], None).0, 200);
    assert_eq!(lines(&asked).len(), before + 1, "the diagnostic asks git its version");

    // A role's save, whole and valid, and a setting's.
    let roles = rig.get("/api/roles");
    let worker = roles.as_array().unwrap().iter().find(|role| role["name"] == "worker").unwrap();
    let mut taken = worker.clone();
    taken["sandbox"] = "off".into();
    assert_eq!(send(&rig, &agent, "PUT", "/api/roles/worker", Some(taken)).0, 403);
    let paused = json!({"value": "on"});
    assert_eq!(send(&rig, &agent, "PUT", "/api/settings/dispatcher.paused", Some(paused)).0, 403);
    assert_eq!(rig.get("/api/roles"), roles);
    assert_eq!(rig.get("/api/settings")["paused"], false);
    // It wrote nothing, and still reads the journal as today.
    assert_eq!(rig.journal(), journal);
    let (status, read) = send(&rig, &agent, "GET", "/api/events?limit=1000", None);
    assert_eq!((status, read.as_array().unwrap().len()), (200, journal.len()));
}

// ---- S34 ---------------------------------------------------------------------------------------

/// What the sheet of that harness and the page of consumption say of its windows: the same.
fn windows(rig: &Rig, harness: &str) -> Vec<Value> {
    let sheets = rig.get("/api/ops/harnesses");
    let sheet = sheets.as_array().unwrap().iter().find(|sheet| sheet["id"] == harness).unwrap();
    let consumed = rig.get("/api/ops/consumption?days=1");
    let used = consumed["harnesses"].as_array().unwrap().iter().find(|h| h["harness"] == harness);
    if let Some(used) = used {
        assert_eq!(used["windows"], sheet["windows"], "{harness}: two pages, two answers");
    }
    sheet["windows"].as_array().unwrap().clone()
}

/// The events of that harness's windows: how many.
fn told(rig: &Rig, harness: &str) -> usize {
    let all = of_kind(rig, "harness.quota");
    all.iter().filter(|event| event["data"]["harness"] == harness).count()
}

/// A line of the stream that tells the windows of `(name, share used, reset in seconds)`.
fn rate_limit(windows: &[(&str, Value, i64)]) -> String {
    let told: serde_json::Map<String, Value> = windows
        .iter()
        .map(|(name, used, reset)| {
            let window = json!({"utilization": used, "resetsAt": reset, "status": "allowed"});
            ((*name).to_owned(), window)
        })
        .collect();
    let info = json!({"status": "allowed", "unifiedWindows": told});
    format!("{}\n", json!({"type": "rate_limit_event", "rate_limit_info": info}))
}

// S34 — quota windows from two sources.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s34_quota_windows_from_two_sources() {
    if !sandbox() {
        return;
    }
    let mut rig = with_claude();
    let (calls, answer) = (rig.root.join("agy.calls"), rig.root.join("agy.usage"));
    // `agy`: a version, a login that is good, a status command that is counted, and a session that
    // hands its card over.
    let agy = program(
        &rig,
        "agy",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n--version) echo {version};;\nlogin) ;;\n\
             usage) echo usage >> '{calls}'; cat '{answer}';;\n\
             *) echo '{{\"event\":\"init\",\"conversation_id\":\"stub-1\"}}'\n\
             wzdr card move \"$WZDR_CARD\" review > /dev/null\n\
             echo '{{\"event\":\"result\",\"result\":{{\"status\":\"SUCCESS\"}}}}';;\nesac\n",
            version = agy::MIN_VERSION,
            calls = calls.display(),
            answer = answer.display(),
        ),
    );
    let config = rig.home.join("config.toml");
    let more = format!("\n[harness.agy]\nprogram = \"{}\"\n", agy.display());
    std::fs::write(&config, text(&config) + &more).unwrap();
    let bucket = |left: f64| {
        let bucket = json!({"id": "bucket-one", "window": "5h", "remaining_fraction": left,
            "reset_time": "2040-01-01T00:00:00Z"});
        json!({"command": {"data": {"groups": [{"name": "Family", "buckets": [bucket]}]}}})
            .to_string()
    };
    std::fs::write(&answer, bucket(0.75)).unwrap();
    // The stub of `claude` hands over from its third launch on.
    let state = rig.home.join(claude::STATE_DIR);
    std::fs::write(state.join("flags"), "a\nb\n").unwrap();
    rig.serve();
    rig.run(&["init"]).ok();
    role(&rig, "worker", &["--harness", "claude-code"]);

    // One run a stream: what its lines tell, and then the card in review.
    let mut played = 0;
    let mut stream = |lines: &str| {
        std::fs::write(state.join("lines"), lines).unwrap();
        played += 1;
        let made = card(&rig, &format!("tells its windows, {played}"), "", BY_HAND);
        let run = ended(&rig, made, 1);
        assert_eq!(end(&run), ("work", "succeeded", "delivered"), "{run}");
    };
    let (soon, later) = (2_200_000_000_i64, 2_200_500_000_i64);
    let first = rate_limit(&[("five_hour", json!(0.25), soon), ("seven_day", json!(0.5), later)]);
    stream(&first);
    let told_first = windows(&rig, "claude-code");
    let read = |window: &Value| {
        assert_eq!(window["source"], "stream", "{window}");
        let name = window["name"].as_str().unwrap().to_owned();
        (name, window["used"].as_f64().unwrap(), window["reset_at"].as_i64().unwrap())
    };
    let seen: Vec<_> = told_first.iter().map(read).collect();
    let row = |name: &str, used: f64, reset: i64| (name.to_owned(), used, reset * 1000);
    assert_eq!(seen, [row("five_hour", 0.25, soon), row("seven_day", 0.5, later)]);
    assert_eq!(told(&rig, "claude-code"), 2, "one event a window");

    // The same reading again: nothing is written.
    stream(&first);
    assert_eq!(windows(&rig, "claude-code"), told_first);
    assert_eq!(told(&rig, "claude-code"), 2);
    // A window resets: its row is replaced, with one event; the other's is as it was.
    let after = soon + 18_000;
    stream(&rate_limit(&[("five_hour", json!(0.0), after), ("seven_day", json!(0.5), later)]));
    let reset = windows(&rig, "claude-code");
    assert_eq!((read(&reset[0]), &reset[1]), (row("five_hour", 0.0, after), &told_first[1]));
    assert_eq!(told(&rig, "claude-code"), 3);
    // Readings nobody can read change nothing.
    stream(
        &(rate_limit(&[("five_hour", json!("a lot"), after)]) + "{\"type\":\"rate_limit_event\"\n"),
    );
    assert_eq!(windows(&rig, "claude-code"), reset);
    assert_eq!(told(&rig, "claude-code"), 3);

    // The harness with a status command was available all along, on a board that ticked at each of
    // those changes, and was asked nothing: it never ran.
    assert_eq!(lines(&calls), [""; 0]);
    assert_eq!(windows(&rig, "agy"), [Value::Null; 0]);
    role(&rig, "worker", &["--harness", "agy"]);
    let run = ended(&rig, card(&rig, "runs on the other", "", BY_HAND), 1);
    assert_eq!(end(&run), ("work", "succeeded", "delivered"), "{run}");
    // The reading is recorded behind the run, and `windows` reads two pages one after the other: it
    // is called once the event, written with the row, says the reading is in.
    wait("the window of the status command", || (told(&rig, "agy") == 1).then_some(()));
    let status = windows(&rig, "agy").remove(0);
    assert_eq!(
        (&status["name"], &status["label"], &status["used"], &status["source"]),
        (&"bucket-one".into(), &"Family — 5h".into(), &0.25.into(), &"status".into())
    );
    // Asked once a period: more ticks — another run is several — ask nothing more.
    ended(&rig, card(&rig, "runs on it again", "", BY_HAND), 1);
    assert_eq!((lines(&calls).len(), told(&rig, "agy")), (1, 1));

    // A third harness runs and tells nothing: no window, and no row made up for it.
    role(&rig, "worker", &["--harness", "fake"]);
    ended(&rig, card(&rig, "tells nothing", "move review", BY_HAND), 1);
    assert_eq!(windows(&rig, "fake"), [Value::Null; 0]);
    assert_eq!(told(&rig, "fake"), 0);

    // The status command answers what cannot be read: the last reading stays, with its instant.
    std::fs::write(&answer, "Service temporarily unavailable\n").unwrap();
    stop(&rig);
    rig.server_mut().wait().unwrap();
    rig.serve();
    wait("the status command asked by the new server", || (lines(&calls).len() == 2).then_some(()));
    // The answer is read by the thread that asked: a run's worth of ticks later it has been.
    ended(&rig, card(&rig, "a while later", "move review", BY_HAND), 1);
    assert_eq!((windows(&rig, "agy"), told(&rig, "agy")), (vec![status], 1));
}

// ---- S35 ---------------------------------------------------------------------------------------

/// The newest page of the journal starts before no event there is.
const FROM_THE_END: i64 = i64::MAX;

/// The journal read backwards from its end through a filter, a page after another, to its first event.
/// `between` is called before each page but the first.
fn backwards(rig: &Rig, filter: &str, limit: usize, mut between: impl FnMut()) -> Vec<Value> {
    let (mut read, mut before) = (Vec::new(), FROM_THE_END);
    loop {
        let page = rig.get(&format!("/api/events?limit={limit}&before={before}{filter}"));
        let page = page.as_array().unwrap();
        assert!(page.len() <= limit, "{} events on a page of {limit}", page.len());
        read.extend(page.iter().cloned());
        if page.len() < limit {
            return read;
        }
        before = number(&page[page.len() - 1]);
        between();
    }
}

// S35 — the time line under writes.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s35_the_time_line_under_writes() {
    let Some(rig) = board() else { return };
    project(&rig, "beside");
    let elsewhere = card_in(&rig, "beside", "of the other project", "", &[]);
    lead(&rig, &["card", "comment", &id(elsewhere), "from the lead"]).ok();
    // A run that writes in the journal for as long as the reader reads.
    let words: String = (0..400).map(|n| format!("comment line {n}\nsleep 20\n")).collect();
    let writer = card(&rig, "writes all the while", &format!("{words}move review"), BY_HAND);
    let newest = || number(&rig.get("/api/events?tail=1")[0]);
    let from = number(&started(&rig, writer, 1));
    wait("the first lines", || {
        (rig.get(&format!("/api/cards/{writer}/comments")).as_array()?.len() > 20).then_some(())
    });

    let top = newest();
    let mut grew = 0;
    let read = backwards(&rig, "", 5, || {
        // An event more at least between two pages: what a reader that counted rows would trip on.
        let seen = newest();
        wait("the journal to grow", || (newest() > seen).then_some(()));
        grew += 1;
    });
    let ids: Vec<i64> = read.iter().map(number).collect();
    assert!(grew > 5 && newest() > ids[0], "nothing was written while it was read");
    assert!(ids[0] >= top, "the first page is the newest");
    // None twice, none missed: each number down to the first, in order.
    assert!(ids.windows(2).all(|two| two[1] == two[0] - 1), "{ids:?}");
    assert_eq!(ids.last(), Some(&1));

    // The writer is stopped: what a filter gives is compared with the whole journal.
    rig.run(&["run", "stop", &id(from)]).ok();
    ended(&rig, writer, 1);
    let whole = backwards(&rig, "", 1000, || {});
    let of = |event: &Value, name: &str| event[name].clone();
    let family = |event: &Value| event["kind"].as_str().unwrap().starts_with("run.");
    let on_card = |event: &Value| event["card_id"] == writer;
    let in_project = |event: &Value| event["project_id"] == 2;
    let by_lead = |event: &Value| event["actor"] == "lead";
    let by_worker = |event: &Value| event["actor"] == "worker-1";
    type Kept<'a> = Box<dyn Fn(&Value) -> bool + 'a>;
    let filters: [(String, Kept); 7] = [
        ("&kind=run.".into(), Box::new(family)),
        ("&kind=run.ended".into(), Box::new(|event| of(event, "kind") == "run.ended")),
        (format!("&card={writer}"), Box::new(on_card)),
        ("&project=beside".into(), Box::new(in_project)),
        ("&actor=lead".into(), Box::new(by_lead)),
        (format!("&kind=run.&card={writer}"), Box::new(move |e| family(e) && on_card(e))),
        ("&project=beside&actor=lead".into(), Box::new(move |e| in_project(e) && by_lead(e))),
    ];
    for (filter, kept) in filters {
        let through = backwards(&rig, &filter, 7, || {});
        let expected: Vec<Value> = whole.iter().filter(|event| kept(event)).cloned().collect();
        assert!(!expected.is_empty() && expected.len() < whole.len(), "{filter} chooses nothing");
        assert_eq!(through, expected, "{filter}");
    }
    assert!(whole.iter().filter(|event| by_worker(event)).count() > 20, "the writer is an agent");

    // A filter with today's way of reading the end of the journal is two ways at once.
    for two in ["tail=5&kind=run.", "after=1&card=1", "tail=5&before=9"] {
        let (status, reply) = send(&rig, &rig.token(), "GET", &format!("/api/events?{two}"), None);
        assert_eq!(status, 400, "{two}: {reply}");
        assert!(sentence(&reply).contains("two ways to read the journal"), "{two}: {reply}");
    }
    assert_eq!(send(&rig, &rig.token(), "GET", "/api/events?project=nobody", None).0, 404);
}

// ---- S36 ---------------------------------------------------------------------------------------

// S36 — settings changed, by the user alone, and what they do to the next card.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s36_settings_changed_by_the_user_alone() {
    let Some(rig) = board() else { return };
    let harness_of = |run: &Value| run["harness"].as_str().unwrap().to_owned();
    let role_of = |name: &str| -> Value {
        let roles = rig.get("/api/roles");
        roles.as_array().unwrap().iter().find(|role| role["name"] == name).unwrap().clone()
    };

    // The role moved to another harness, with another model: the next card runs there.
    let script = "commit a.txt a\nmove review\nreview approve read";
    role(&rig, "worker", &["--harness", "fake-oneshot", "--model", "a-small-one"]);
    assert_eq!(role_of("worker")["model"], "a-small-one");
    // The rule: a reviewer of the author's own harness reads nothing.
    role(&rig, "qc", &["--harness", "fake-oneshot"]);
    rig.run(&["setting", "set", "review.cross_harness", "require"]).ok();
    let moved = card(&rig, "on the new harness", script, &["--status", "todo"]);
    assert_eq!(harness_of(&ended(&rig, moved, 1)), "fake-oneshot");
    let held = waits_for(&rig, moved, "no_independent_reviewer");
    assert_eq!(held["author_harness"], "fake-oneshot");
    assert_eq!(runs(&rig, moved).len(), 1, "no review was started");
    role(&rig, "qc", &["--harness", "fake"]);
    until(&rig, moved, "the approval", |card| card["review_state"] == "approved");
    assert_eq!(harness_of(&runs(&rig, moved)[1]), "fake");

    // The pause holds what would start, and what it holds starts at its end.
    rig.run(&["setting", "set", "dispatcher.paused", "on"]).ok();
    let paused = card(&rig, "while it is paused", "move review", BY_HAND);
    waits_for(&rig, paused, "paused");
    rig.run(&["card", "comment", &id(paused), "a change, and so a tick"]).ok();
    let ticked = || rig.get("/api/ops/diagnostic")["checks"][3]["detail"].clone();
    assert_eq!(ticked(), "the dispatcher is paused");
    assert_eq!(runs(&rig, paused), [Value::Null; 0]);
    rig.run(&["setting", "set", "dispatcher.paused", "off"]).ok();
    ended(&rig, paused, 1);

    // The lead reads every value, and saves none.
    for path in ["/api/roles", "/api/settings"].iter().chain(&OPERATIONS) {
        assert_eq!(send(&rig, &rig.lead_token(), "GET", path, None).0, 200, "{path}");
    }
    let (roles, settings) = (rig.get("/api/roles"), rig.get("/api/settings"));
    let saved = || of_kind(&rig, "role.saved").len() + of_kind(&rig, "setting.changed").len();
    let before = saved();
    for refused in [
        &["--json", "role", "set", "worker", "--model", "another"][..],
        &["--json", "role", "disable", "qc"],
        &["--json", "setting", "set", "dispatcher.paused", "on"],
    ] {
        let ran = lead(&rig, refused);
        assert_eq!((ran.code, ran.out.as_str()), (1, ""), "{refused:?}: {}", ran.err);
        let error: Value = serde_json::from_str(&ran.err).unwrap();
        assert_eq!(error["error"]["status"], 403, "{refused:?}: {error}");
    }

    // A role without a network on a harness that needs it: the sentence, and nothing saved.
    let mut alone = role_of("worker");
    alone["harness"] = "claude-code".into();
    alone["network"] = "none".into();
    let (status, reply) = send(&rig, &rig.token(), "PUT", "/api/roles/worker", Some(alone));
    assert_eq!(status, 400, "{reply}");
    let said = "the harness `claude-code` needs the network: set the role's network to `host`";
    assert_eq!(sentence(&reply), said);
    assert_eq!(
        (rig.get("/api/roles"), rig.get("/api/settings"), saved()),
        (roles, settings, before)
    );
}

// ---- S37 ---------------------------------------------------------------------------------------

/// The commands a page names, as they are written: a line of a block or a span that starts so.
fn commands(page: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut block = false;
    for line in page.lines() {
        if line.trim_start().starts_with("```") {
            block = !block;
        } else if block {
            found.extend(line.trim().starts_with("wzdr ").then(|| line.trim().to_owned()));
        } else {
            let spans = line.split('`').skip(1).step_by(2);
            found.extend(spans.filter(|span| span.starts_with("wzdr ")).map(str::to_owned));
        }
    }
    found
}

/// How many headings a page has at each level, those of its blocks of code left out.
fn headings(page: &str) -> Vec<usize> {
    let mut block = false;
    let text = page.lines().filter(|line| {
        block ^= line.trim_start().starts_with("```");
        !block && line.starts_with('#')
    });
    text.map(|line| line.bytes().take_while(|byte| *byte == b'#').count()).collect()
}

// S37 — the documentation, in two languages: what it names is on this binary. How its pages are drawn
// offline is `app/e2e/scenarios-ops.spec.ts`.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s37_every_command_the_guide_names_is_on_the_binary() {
    let guide = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/guide"));
    let pages = names(&guide.join("en"));
    assert_eq!(names(&guide.join("fr")), pages);
    assert_eq!(pages.len(), 16, "{pages:?}");
    let help = |words: &[&str]| -> Option<String> {
        let ran = Command::new(support::WZDR).args(words).arg("--help").output().unwrap();
        ran.status.success().then(|| String::from_utf8(ran.stdout).unwrap())
    };
    let mut asked = BTreeSet::new();
    for page in pages {
        let (english, french) =
            (text(&guide.join("en").join(&page)), text(&guide.join("fr").join(&page)));
        assert_eq!(
            commands(&english),
            commands(&french),
            "{page}: the commands of its two languages"
        );
        assert_eq!(
            headings(&english),
            headings(&french),
            "{page}: the sections of its two languages"
        );
        for named in commands(&english) {
            // The words before the first that is no name of a command: a flag, a value, a number.
            let word = |word: &&str| word.bytes().all(|byte| byte.is_ascii_lowercase());
            let words: Vec<&str> = named.split_whitespace().skip(1).take_while(word).collect();
            let Some(first) = words.first() else { continue };
            let of_first = help(&[first]).unwrap_or_else(|| panic!("{page}: `{named}`"));
            if of_first.contains("\nCommands:\n") && words.len() > 1 {
                assert!(help(&words[..2]).is_some(), "{page}: `{named}`");
            }
            asked.insert(words[0].to_owned());
        }
    }
    assert!(asked.len() > 8, "the guide names too little: {asked:?}");
}

// ---- S38 ---------------------------------------------------------------------------------------

/// The grace S38 gives in place of the five minutes: long enough to see that nothing is stopped in it.
const GRACE: Duration = Duration::from_secs(6);

// S38 — a run that handed over and stays, and what the figures make of it.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s38_a_run_that_handed_over_and_stays() {
    let Some(rig) = board() else { return };
    // The board again, on a server whose grace is short.
    stop(&rig);
    let mut serve = rig.command(&["serve", "--detach", "--port", "0"]);
    serve.env("WZDR_FAKE_HANDOVER_GRACE_MS", GRACE.as_millis().to_string());
    Ran::from(serve.output().unwrap()).ok();
    role(&rig, "worker", &["--max-instances", "2"]);
    // Its last command never returns: an hour, against a grace of a few seconds.
    let stays = "sleep 3600000";
    let script = format!("commit a.txt a\nmove review\nreview approve read\n{stays}");
    let review = &["--reviewer", "qc", "--status", "todo"];
    let handed = card(&rig, "handed over and stays", &script, review);
    let asked = card(&rig, "asks and stays", &format!("ask Shall I go on?\n{stays}"), BY_HAND);
    until(&rig, handed, "the card in review", |card| card["status"] == "review");
    until(&rig, asked, "the question", |card| !card["frozen"].is_null());
    let work: Vec<Value> = [handed, asked].iter().map(|card| started(&rig, *card, 1)).collect();
    // Both stay. The card in review waits for its author to leave, and the page shows no length yet.
    for (card, run) in [handed, asked].iter().zip(&work) {
        assert_eq!(why(&rig, *card)["code"], "running");
        assert!(left_running(&rig, number(run)));
    }

    let limit = GRACE + Duration::from_millis(STOP_GRACE_MS) + Duration::from_secs(60);
    let over = |card: i64| {
        within(limit, "the end of the grace", || {
            runs(&rig, card).into_iter().next().filter(|run| !run["ended_at"].is_null())
        })
    };
    let (delivered, question) = (over(handed), over(asked));
    // Each ends a success, with the cause the board says, and leaves no process.
    assert_eq!(end(&delivered), ("work", "succeeded", "delivered"));
    assert_eq!(end(&question), ("work", "succeeded", "asked"));
    for (run, kind) in [(&delivered, "card.moved"), (&question, "request.asked")] {
        wait("its processes gone", || (!left_running(&rig, number(run))).then_some(()));
        // Not a moment before the end of its grace, which is counted from its hand-over.
        let mut told = of_kind(&rig, kind).into_iter().filter(|e| e["run_id"] == run["id"]);
        let handed_at = told.next().unwrap()["at"].as_i64().unwrap();
        let stayed = Duration::from_millis((run["ended_at"].as_i64().unwrap() - handed_at) as u64);
        assert!((GRACE..limit).contains(&stayed), "it stayed {stayed:?}");
    }
    assert_eq!(rig.get("/api/ops/incidents"), json!({"open": [], "recent": []}));

    // The review starts then, and not before. It is played by the same script, which stays too: the
    // figures are read while it does.
    let reading = started(&rig, handed, 2);
    assert_eq!(reading["kind"], "review");
    let waited = reading["started_at"].as_i64().unwrap() - delivered["ended_at"].as_i64().unwrap();
    assert!((0..30_000).contains(&waited), "the review waited {waited} ms");
    // The page's figures are to that end, and the wait of the review from it.
    let page = rig.get("/api/ops/performance?days=7");
    let of_work =
        page["runs"].as_array().unwrap().iter().find(|row| row["kind"] == "work").unwrap();
    assert_eq!(of_work["stats"]["count"], 2, "{of_work}");
    let longest = of_work["stats"]["max_secs"].as_u64().unwrap();
    assert!((GRACE.as_secs()..limit.as_secs()).contains(&longest), "{of_work}");
    assert_eq!(page["review_wait"]["count"], 1, "{page}");
    assert!(page["review_wait"]["max_secs"].as_u64().unwrap() < 30, "{page}");
}

// ---- S39 ---------------------------------------------------------------------------------------

/// The forge's program: it notes its calls, gives each pull request the next number, and says of each
/// what the test has put in `<number>.json` — open while there is none.
const FORGE: &str = r#"#!/bin/sh
d='@STATE@'
[ "$1" = --version ] && { echo 'gh version @VERSION@ (2024-01-01)'; exit 0; }
printf '%s\n' "$*" >> "$d/calls"
case "$1 $2" in
"pr create")
  cat > "$d/body"
  n=$(($(cat "$d/count" 2>/dev/null || echo 0) + 1)); echo $n > "$d/count"
  echo "https://forge.invalid/owner/repo/pull/$n";;
"pr view")
  n=${3##*/}
  [ -f "$d/$n.json" ] || echo '{"state":"OPEN","baseRefName":"main","mergeCommit":null,"mergeable":"MERGEABLE","files":[]}'
  cat "$d/$n.json" 2>/dev/null; exit 0;;
*) exit 1;;
esac
"#;

/// The branches of a repository but its main one.
fn branches(repo: &Path) -> Vec<String> {
    let all = git(repo, &["for-each-ref", "--format=%(refname:short)", "refs/heads"]);
    all.lines().filter(|name| *name != "main").map(str::to_owned).collect()
}

// S39 — a pull request in place of a merge. The forge is a bare repository and a script: this was
// never played against a real one.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s39_a_pull_request_in_place_of_a_merge() {
    if !sandbox() {
        return;
    }
    let mut rig = Rig::bare();
    let state = rig.root.join("forge");
    std::fs::create_dir_all(&state).unwrap();
    let body =
        FORGE.replace("@STATE@", state.to_str().unwrap()).replace("@VERSION@", forge::MIN_VERSION);
    let forge = program(&rig, "gh-of-the-test", &body);
    configure(&rig, &format!("[forge]\nprogram = \"{}\"\n", forge.display()));
    rig.serve();
    rig.run(&["init"]).ok();
    role(&rig, "worker", &["--harness", "fake"]);
    hands(&rig);
    // Three projects: one switched, one switched whose repository has no remote, and one that merges
    // locally though it has a remote too.
    let remote = origin(&rig, &rig.repo, "origin.git");
    let bare = project(&rig, "no-remote");
    let local = project(&rig, "local");
    let of_local = origin(&rig, &local, "local.git");
    for switched in ["repo", "no-remote"] {
        rig.run(&["project", "set", switched, "--merge", "pull_request"]).ok();
    }
    let started_at = git(&rig.repo, &["rev-parse", "main"]);

    // An agent does not switch the mode back.
    let holds = card(&rig, "holds a token", "commit held.txt held\nsleep 60000", BY_HAND);
    let agent = token_of(&rig, holds);
    let back = json!({"merge_mode": "local"});
    let (status, reply) = send(&rig, &agent, "PATCH", "/api/projects/repo", Some(back));
    assert_eq!(status, 403, "{reply}");
    assert_eq!(rig.get("/api/projects/repo")["merge_mode"], "pull_request");
    rig.run(&["run", "stop", &id(number(&runs(&rig, holds)[0]))]).ok();

    let script = |file: &str| format!("commit {file} of {file}\nmove review");
    let lands = card(&rig, "lands", &script("lands.txt"), BY_HAND);
    // The card is validated: pushed under its own name and opened, it waits with its address, and the
    // main branch has not moved.
    let address = |n: u32| format!("https://forge.invalid/owner/repo/pull/{n}");
    validate(&rig, lands);
    let waits = waits_for(&rig, lands, "awaiting_pull_request");
    assert_eq!((&waits["url"], &waits["detail"]), (&address(1).into(), &Value::Null), "{waits}");
    assert_eq!(rig.card(lands)["pull_request"], address(1));
    let run = ended(&rig, lands, 2);
    assert_eq!(end(&run), ("merge", "succeeded", "pull_request_opened"));
    let pushed = branches(&remote);
    let tip = git(&remote, &["rev-parse", &pushed[0]]);
    assert_eq!(pushed, [format!("card/{lands}-{}", &tip[..8])]);
    assert_eq!(git(&rig.repo, &["rev-parse", "main"]), started_at);
    assert!(
        text(&state.join("body")).ends_with(&format!("\n\nOpened by wzdr for card {lands}.\n"))
    );

    // The queue is free behind it: two more of the same project open theirs while it waits.
    let closes = card(&rig, "is closed", &script("closes.txt"), BY_HAND);
    validate(&rig, closes);
    waits_for(&rig, closes, "awaiting_pull_request");
    let conflicts = card(&rig, "is in conflict", &script("conflicts.txt"), BY_HAND);
    validate(&rig, conflicts);
    waits_for(&rig, conflicts, "awaiting_pull_request");
    assert_eq!(why(&rig, lands)["code"], "awaiting_pull_request");
    assert_eq!(branches(&remote).len(), 3);

    // No remote: it waits with what is missing, charged nothing, and nothing is pushed anywhere.
    let stuck = card_in(&rig, "no-remote", "has nowhere to go", &script("stuck.txt"), BY_HAND);
    validate(&rig, stuck);
    let waits = waits_for(&rig, stuck, "project_not_ready");
    assert!(waits["detail"].as_str().unwrap().contains("no remote `origin`"), "{waits}");
    assert!(rig.card(stuck)["pull_request"].is_null());
    assert_eq!(subjects(&bare, "main"), ["start"]);

    // The project that merges locally does, beside them, and reaches neither its remote nor the forge.
    let own = card_in(&rig, "local", "merges locally", &script("own.txt"), BY_HAND);
    validate(&rig, own);
    merged(&rig, own);
    assert_eq!(subjects(&local, "main"), ["of own.txt", "start"]);
    assert_eq!(
        (branches(&of_local), subjects(&of_local, "main")),
        (vec![], vec!["start".to_owned()])
    );
    let calls = lines(&state.join("calls"));
    let created: Vec<&String> = calls.iter().filter(|call| call.starts_with("pr create")).collect();
    assert_eq!(created.len(), 3, "{calls:?}");
    let to = format!("--repo {} --base main --head card/", remote.display());
    assert!(created.iter().all(|call| call.contains(&to)), "{calls:?}");

    // On the forge, somebody merges the first as one commit, closes the second, and lets the third
    // fall behind. The next read is five minutes away: a server that starts reads at once.
    let desk = rig.root.join("desk");
    git(&rig.root, &["clone", "-q", remote.to_str().unwrap(), desk.to_str().unwrap()]);
    git(&desk, &["config", "user.name", "Somebody"]);
    git(&desk, &["config", "user.email", "somebody@wzdr.invalid"]);
    git(&desk, &["merge", "-q", "--squash", &format!("origin/{}", pushed[0])]);
    git(&desk, &["commit", "-qm", "lands (#1)"]);
    git(&desk, &["push", "-q", "origin", "main"]);
    let squashed = git(&desk, &["rev-parse", "main"]);
    let view = |state: &str, commit: Value, mergeable: &str| {
        json!({"state": state, "baseRefName": "main", "mergeCommit": commit, "mergeable": mergeable,
            "files": [{"path": "lands.txt"}]})
        .to_string()
    };
    let merged_view = view("MERGED", json!({"oid": squashed}), "UNKNOWN");
    std::fs::write(state.join("1.json"), merged_view).unwrap();
    std::fs::write(state.join("2.json"), view("CLOSED", Value::Null, "UNKNOWN")).unwrap();
    std::fs::write(state.join("3.json"), view("OPEN", Value::Null, "CONFLICTING")).unwrap();
    stop(&rig);
    rig.server_mut().wait().unwrap();
    rig.serve();

    // Merged: the local main branch follows, the card lands and everything of it is removed.
    assert_eq!(merged(&rig, lands)["merged_sha"], squashed);
    assert_eq!(git(&rig.repo, &["rev-parse", "main"]), squashed);
    assert_eq!(text(&rig.repo.join("lands.txt")), "of lands.txt\n");
    let left = [
        rig.repo.join(format!(".worktrees/card-{lands}")),
        rig.repo.join(format!(".git/worktrees/card-{lands}")),
        rig.home.join(format!("objects/card-{lands}")),
        rig.home.join(format!("merge/merge-{lands}")),
    ];
    wait("the card cleaned", || {
        let gone = left.iter().all(|path| !path.exists());
        (gone && !branches(&rig.repo).contains(&format!("card/{lands}"))).then_some(())
    });
    assert_eq!(git(&rig.repo, &["status", "--porcelain"]), "");
    // Closed: the card is back with its cause, and its author is told of it.
    // (Read in the journal: the author takes the card up again at once, which clears the mark.)
    let returned = wait("the card back", || {
        of_kind(&rig, "card.returned").into_iter().find(|event| event["card_id"] == closes)
    });
    assert_eq!(returned["data"]["cause"], "pull_request_closed", "{returned}");
    let back = rig.card(closes);
    assert!(back["pull_request"].is_null() && back["merged_sha"].is_null(), "{back}");
    let resumed = started(&rig, closes, 3);
    assert_eq!(
        (&resumed["kind"], &resumed["resumed_from"]),
        (&"work".into(), &runs(&rig, closes)[0]["id"])
    );
    // In conflict: it still waits, with what is in the way.
    let said =
        wait("what is in the way", || why(&rig, conflicts)["detail"].as_str().map(str::to_owned));
    assert!(said.contains("in conflict with the main branch"), "{said}");
    // The local project was asked about by nobody.
    let calls = lines(&state.join("calls"));
    assert!(calls.iter().all(|call| !call.contains("local.git")), "{calls:?}");

    // The forge cannot be asked any more: the card that waits says so, and loses nothing.
    std::fs::remove_file(&forge).unwrap();
    stop(&rig);
    rig.server_mut().wait().unwrap();
    rig.serve();
    let said = wait("the forge that cannot be asked", || {
        let said = why(&rig, conflicts)["detail"].as_str()?.to_owned();
        said.contains("gh-of-the-test").then_some(said)
    });
    assert_eq!(rig.card(conflicts)["pull_request"], address(3), "{said}");
}

// ---- S40 ---------------------------------------------------------------------------------------

// S40 — the configuration of an earlier version.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s40_the_configuration_of_an_earlier_version() {
    for version in versions() {
        let mut rig = Rig::from_home(&version);
        let file = rig.home.join("config.toml");
        let kept = rig.home.join("config.toml.v1.bak");
        let old = std::fs::read(&file).unwrap();
        assert!(String::from_utf8_lossy(&old).contains("config_version = 1"), "{version}");
        rig.serve();
        // Rewritten as this version's, with the values it had; as it was beside, byte for byte.
        let table =
            |bytes: &[u8]| -> toml::Table { String::from_utf8_lossy(bytes).parse().unwrap() };
        let (was, now) = (table(&old), table(&std::fs::read(&file).unwrap()));
        assert_eq!(
            now["config_version"].as_integer(),
            Some(i64::from(CONFIG_VERSION)),
            "{version}"
        );
        for (section, value) in was.iter().filter(|(name, _)| *name != "config_version") {
            assert_eq!(&now[section], value, "{version}: [{section}]");
        }
        assert!(now.contains_key("forge"), "{version}: {now}");
        assert!(std::fs::read(&kept).unwrap() == old, "{version}: the file as it was");
        // Once: a second start writes neither.
        let written = std::fs::read(&file).unwrap();
        std::fs::remove_file(&kept).unwrap();
        stop(&rig);
        rig.server_mut().wait().unwrap();
        rig.serve();
        assert!(!kept.exists() && std::fs::read(&file).unwrap() == written, "{version}: again");
    }

    // A key nobody knows, and a file of a later version: refused at the start by name.
    let later = CONFIG_VERSION + 1;
    let unknown = format!("config_version = {CONFIG_VERSION}\n\n[forge]\nprogramme = \"gh\"\n");
    let cases = [
        (unknown, "unknown field `programme`".to_owned()),
        (format!("config_version = {later}\n"), format!("`config_version = {later}`")),
    ];
    for (written, named) in cases {
        let rig = Rig::bare();
        std::fs::create_dir_all(&rig.home).unwrap();
        std::fs::write(rig.home.join("config.toml"), &written).unwrap();
        let refused = rig.run(&["serve", "--port", "0"]);
        assert_eq!((refused.code, refused.out.as_str()), (1, ""), "{}", refused.err);
        assert!(
            refused.err.contains("config.toml") && refused.err.contains(&named),
            "{}",
            refused.err
        );
        // Nothing written: the file is as it was, no copy beside it, no board begun.
        assert_eq!(text(&rig.home.join("config.toml")), written);
        let begun = names(&rig.home);
        assert!(!begun.contains("wzdr.db") && !begun.contains("config.toml.v1.bak"), "{begun:?}");
    }
}

// ---- S41 ---------------------------------------------------------------------------------------

/// The titles of the cards a database file holds.
fn titles(database: &Path) -> Vec<String> {
    let conn = read_only(database);
    let mut rows = conn.prepare("SELECT title FROM cards ORDER BY id").unwrap();
    rows.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
}

// S41 — a backup by hand, and a way back.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s41_a_backup_by_hand_and_a_way_back() {
    let Some(mut rig) = board() else { return };
    // A board at work: a run writes while the copy is made.
    let words: String = (0..400).map(|n| format!("comment line {n}\nsleep 20\n")).collect();
    let busy = card(&rig, "at work while it is copied", &words, BY_HAND);
    started(&rig, busy, 1);
    let said = rig.run(&["backup"]).ok();
    let copy = PathBuf::from(said.trim_end());
    assert_eq!(backups(&rig, "wzdr-manual-"), std::slice::from_ref(&copy));
    // It opens, whole, and holds the board of that instant.
    let sound: String =
        read_only(&copy).query_row("PRAGMA integrity_check", [], |row| row.get(0)).unwrap();
    assert_eq!(sound, "ok");
    assert_eq!(titles(&copy), ["at work while it is copied"]);
    assert_eq!(count(&copy, "schema_migrations"), i64::from(SCHEMA_VERSION));
    // The journal is untouched: the copy is no event, and the board goes on.
    let events = of_kind(&rig, "card.commented").len();
    wait("the board to go on", || (of_kind(&rig, "card.commented").len() > events).then_some(()));
    let kinds: BTreeSet<String> = rig.journal().into_iter().collect();
    assert!(kinds.iter().all(|kind| !kind.contains("backup")), "{kinds:?}");
    let after = card(&rig, "made after the copy", "", &[]);

    // With the server up, the way back is refused and nothing moves.
    let refused = rig.run(&["restore", copy.to_str().unwrap()]);
    assert_eq!((refused.code, refused.out.as_str()), (1, ""), "{}", refused.err);
    assert!(refused.err.contains("a server is running"), "{}", refused.err);
    assert_eq!(rig.card(after)["title"], "made after the copy");
    assert!(backups(&rig, "wzdr-before-restore-").is_empty());

    // With it down: the board is the copy's, and the one it replaced is kept.
    stop(&rig);
    rig.server_mut().wait().unwrap();
    rig.run(&["restore", copy.to_str().unwrap()]).ok();
    let replaced = backups(&rig, "wzdr-before-restore-");
    assert_eq!(replaced.len(), 1, "{replaced:?}");
    assert_eq!(titles(&replaced[0]), ["at work while it is copied", "made after the copy"]);
    rig.serve();
    let cards = rig.get("/api/cards");
    let read: Vec<&Value> = cards.as_array().unwrap().iter().map(|card| &card["title"]).collect();
    assert_eq!(read, ["at work while it is copied"]);
    assert!(copy.is_file(), "the copy is still there");
}
