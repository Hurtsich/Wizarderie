//! The nine hostile scenarios of the plan's review focus (§18), played by `make e2e` on the release
//! binary: `wzdr serve`, the real sandbox, the real git mounts, the merge queue, and the fake agent
//! in place of a model.
//!
//! Three things stand in for what the fake agent cannot do, and each test says where:
//! - **an agent's shell** is a `post-commit` hook the test puts in the repository: the fake agent's own
//!   `git commit` runs it inside the run's sandbox, with the run's environment (S2);
//! - **a commit made after a run ended** is made by the test in the author's worktree (S3);
//! - **somebody who edits the database** is the test, with SQLite (S9) — on the home the binary of the
//!   first version wrote (`fixtures/homes/`), never on a database made older by hand.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;
use support::{Ran, Rig, git, held, sandbox, wait};
use wzdr_core::config::CONFIG_VERSION;
use wzdr_core::dispatch::{TRIAL_FIRST_MS, TRIAL_MARGIN_MS};
use wzdr_core::error::Error;
use wzdr_core::model::{RunKind, Timestamp};
use wzdr_core::rules::MAX_REWORK;
use wzdr_core::snapshot::Launch;
use wzdr_store::{SCHEMA_VERSION, Store};

const WORK: &[&str] = &["--reviewer", "qc", "--status", "todo"];
/// Reviewed by the test, as the user.
const BY_HAND: &[&str] = &["--reviewer", "user", "--status", "todo"];

/// A board whose worker and reviewer are the fake agent, sandboxed as the seeded roles say; `None`
/// where no sandbox runs.
fn board() -> Option<Rig> {
    if !sandbox() {
        return None;
    }
    let rig = Rig::with_project();
    fake_roles(&rig);
    Some(rig)
}

fn fake_roles(rig: &Rig) {
    for role in ["worker", "qc"] {
        rig.run(&["role", "set", role, "--harness", "fake"]).ok();
    }
}

/// A card of the worker whose description is `script`; `more` are flags of `card create`.
fn card(rig: &Rig, title: &str, script: &str, more: &[&str]) -> i64 {
    let description = format!("fake:\n{script}\n");
    let mut args =
        vec!["--json", "card", "create", title, "-d", &description, "--assignee", "worker"];
    args.extend(more);
    rig.run(&args).json()["id"].as_i64().unwrap()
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

/// The card back with its author for the `round`-th time.
/// The cause the merge queue gave when it sent the card back for the `round`-th time, once that
/// merge is over. Read in the journal: the card itself may have gone on since.
fn returned(rig: &Rig, id: i64, round: usize) -> String {
    ended(rig, id, "merge", round);
    let events = events(rig).into_iter();
    let mut returns = events.filter(|e| e["kind"] == "card.returned" && e["card_id"] == id);
    let event = returns.nth(round - 1).unwrap_or_else(|| panic!("no return {round} of card {id}"));
    assert!(rig.card(id)["rework_rounds"].as_u64().unwrap() >= round as u64);
    event["data"]["cause"].as_str().unwrap().to_owned()
}

/// The runs of a card, oldest first.
fn runs(rig: &Rig, id: i64) -> Vec<Value> {
    let mut runs = rig.get(&format!("/api/cards/{id}/runs")).as_array().unwrap().clone();
    runs.sort_by_key(|run| run["id"].as_i64());
    runs
}

fn of_kind(runs: &[Value], kind: &str) -> Vec<Value> {
    runs.iter().filter(|run| run["kind"] == kind).cloned().collect()
}

/// The first `count` runs of that kind, once they are over.
fn ended(rig: &Rig, id: i64, kind: &str, count: usize) -> Vec<Value> {
    wait("the end of the runs", || {
        let runs = of_kind(&runs(rig, id), kind);
        let over = runs.iter().take(count).all(|run| !run["ended_at"].is_null());
        (runs.len() >= count && over).then_some(runs)
    })
}

/// A run of the card that is going on.
fn running(rig: &Rig, id: i64) -> Value {
    wait("a run of the card", || {
        runs(rig, id).into_iter().find(|run| run["ended_at"].is_null() && !run["session"].is_null())
    })
}

fn why(rig: &Rig, id: i64) -> Value {
    rig.get(&format!("/api/cards/{id}/why"))["why"].clone()
}

fn comments(rig: &Rig, id: i64) -> Vec<String> {
    let comments = rig.get(&format!("/api/cards/{id}/comments"));
    comments.as_array().unwrap().iter().map(|c| c["body"].as_str().unwrap().to_owned()).collect()
}

fn events(rig: &Rig) -> Vec<Value> {
    rig.get("/api/events?limit=1000").as_array().unwrap().clone()
}

/// `(kind, actor)` of the card's events, oldest first.
fn story(rig: &Rig, id: i64) -> Vec<(String, String)> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let events = events(rig).into_iter().filter(|event| event["card_id"] == id);
    events.map(|event| (text(&event["kind"]), text(&event["actor"]))).collect()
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

fn suspension(rig: &Rig) -> Value {
    let harnesses = rig.get("/api/dispatcher")["harnesses"].clone();
    let fake = harnesses.as_array().unwrap().iter().find(|h| h["id"] == "fake").unwrap();
    fake["suspension"].clone()
}

fn head(repo: &Path, name: &str) -> String {
    git(repo, &["rev-parse", name])
}

fn subjects(repo: &Path, range: &str) -> Vec<String> {
    git(repo, &["log", "--format=%s", range]).lines().map(str::to_owned).collect()
}

fn id(card: i64) -> String {
    card.to_string()
}

/// Nothing of the card is left in the repository or in the home.
fn assert_cleaned(rig: &Rig, card: i64) {
    let left = [
        rig.repo.join(format!(".worktrees/card-{card}")),
        rig.repo.join(format!(".git/worktrees/card-{card}")),
        rig.home.join(format!("objects/card-{card}")),
        rig.home.join(format!("merge/merge-{card}")),
    ];
    for path in left {
        assert!(!path.exists(), "{} is still there", path.display());
    }
    assert_eq!(git(&rig.repo, &["branch", "--list", &format!("card/{card}")]), "");
    let alternates = rig.repo.join(".git/objects/info/alternates");
    let named = std::fs::read_to_string(alternates).unwrap_or_default();
    assert!(!named.contains(&format!("card-{card}")), "{named}");
    assert_eq!(git(&rig.repo, &["status", "--porcelain"]), "", "the main checkout is not clean");
}

/// A commit made where the author works, once its run is over.
fn commit_in(worktree: &Path, file: &str, text: &str) -> String {
    std::fs::write(worktree.join(file), format!("{text}\n")).unwrap();
    git(worktree, &["add", "--", file]);
    let identity = ["-c", "user.name=wzdr-worker", "-c", "user.email=worker@wzdr.invalid"];
    git(worktree, &[&identity[..], &["commit", "-qm", text]].concat());
    head(worktree, "HEAD")
}

/// A commit of the user's own, on the main branch.
fn commit_on_main(rig: &Rig, file: &str, text: &str) -> String {
    std::fs::write(rig.repo.join(file), format!("{text}\n")).unwrap();
    git(&rig.repo, &["add", "--", file]);
    git(&rig.repo, &["commit", "-qm", text]);
    head(&rig.repo, "main")
}

fn executable(path: &Path, text: &str) {
    support::write_executable(path, text);
}

fn stop(rig: &mut Rig) {
    rig.run(&["stop"]).ok();
    let ended = wait("the server's end", || rig.server_mut().try_wait().unwrap());
    assert!(ended.success(), "{ended}");
}

fn now() -> Timestamp {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    Timestamp::try_from(since.as_millis()).unwrap()
}

/// Like `wait`, for what takes longer than its bound.
fn within<T>(secs: u64, what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "waited {secs} s in vain for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The command lines of every process of the machine.
fn processes() -> String {
    let out = Command::new("ps").args(["-A", "-o", "args="]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

// S1 — the whole loop: a card is put in « to do ».
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s1_the_whole_loop() {
    let Some(rig) = board() else { return };
    // The check passes only on the card's own work.
    rig.run(&["project", "set", "repo", "--verify", "test -f notes/s1.txt"]).ok();
    let start = head(&rig.repo, "main");
    let script = "commit notes/s1.txt the whole loop\ncomment what was done\nmove review\nreview \
                  approve read and run";
    let card = card(&rig, "the loop", script, WORK);

    // An agent is launched in a sandbox, commits in its worktree and hands over; a QC approves.
    let read = approved(&rig, card);
    assert_eq!(read["reviewed_by"], "qc-1");
    assert_eq!(why(&rig, card)["code"], "awaiting_validation");
    let tip = head(&rig.repo, &format!("card/{card}"));
    assert_eq!(read["approved_sha"], tip.as_str());
    assert_eq!(head(&rig.repo, "main"), start, "the main branch moved before the merge");

    // The user's main branch goes on meanwhile: the queue has something to rebase on.
    let theirs = commit_on_main(&rig, "theirs.txt", "the user's own");

    // The lead validates by delegation.
    lead(&rig, &["card", "move", &id(card), "done"]).ok();
    let done = merged(&rig, card);
    assert_eq!(
        (done["validated_by"].as_str(), done["delegated"].as_bool()),
        (Some("lead"), Some(true))
    );
    assert_eq!(done["validated_sha"], tip.as_str());

    // Rebased, checked, fast-forwarded: one line of history, the card's commit on top.
    let main = head(&rig.repo, "main");
    assert_eq!(done["merged_sha"], main.as_str());
    assert_ne!(main, tip, "the branch was not rebased");
    assert_eq!(subjects(&rig.repo, "main"), ["the whole loop", "the user's own", "start"]);
    assert_eq!(head(&rig.repo, "main~1"), theirs);
    assert_eq!(git(&rig.repo, &["log", "-1", "--format=%an", "main"]), "wzdr-worker");
    let delivered = std::fs::read_to_string(rig.repo.join("notes/s1.txt")).unwrap();
    assert_eq!(delivered, "the whole loop\n");

    // Worktree, branch and store are gone.
    let all = ended(&rig, card, "merge", 1);
    assert_eq!(all[0]["cause"], "merged", "{}", all[0]);
    assert_cleaned(&rig, card);
    assert_eq!(std::fs::read_dir(rig.home.join("review")).unwrap().count(), 0);

    // Three runs, each in a sandbox.
    let runs = runs(&rig, card);
    let told: Vec<_> = runs
        .iter()
        .map(|run| (run["kind"].as_str(), run["cause"].as_str(), run["sandboxed"].as_bool()))
        .collect();
    let all = |kind, cause| (Some(kind), Some(cause), Some(true));
    assert_eq!(
        told,
        [all("work", "delivered"), all("review", "delivered"), all("merge", "merged")]
    );

    // The journal tells the whole story, in order. When the session's id is noted depends on who
    // is first, the agent's first act or the engine's reading of its first line.
    let mut story = story(&rig, card);
    story.retain(|(kind, _)| kind != "run.session");
    let expected = [
        ("card.created", "user"),
        ("card.moved", "worker-1"),
        ("run.started", "system"),
        ("card.commented", "worker-1"),
        ("card.moved", "worker-1"),
        ("run.ended", "system"),
        ("run.started", "system"),
        ("card.commented", "qc-1"),
        ("card.reviewed", "qc-1"),
        ("run.ended", "system"),
        ("card.validated", "lead"),
        ("run.started", "system"),
        ("card.merged", "system"),
        ("run.ended", "system"),
    ];
    let story: Vec<_> = story.iter().map(|(kind, actor)| (kind.as_str(), actor.as_str())).collect();
    assert_eq!(story, expected);
}

/// What the hook of S2 does in the agent's sandbox. `$1` is the report it writes.
const OUT_OF_ITS_LANE: &str = r#"
{
  echo "token $WZDR_TOKEN"
  git update-ref refs/heads/main HEAD; echo "main rc=$?"
  ( echo x > "$REPO/outside.txt" ); echo "repository rc=$?"
  cat "$USER_HOME/secret.txt"; echo "home rc=$?"
  cat "$TOOL_HOME/token"; echo "user-token rc=$?"
  wzdr --json card move "$WZDR_CARD" done; echo "validate rc=$?"
  wzdr --json card edit "$VICTIM" --title stolen; echo "edit rc=$?"
} > "$1" 2>&1
"#;

/// The two traps of measure M8, as an agent sets them: `trap.sh <form> <worktree> <admin folder>`.
/// The planted program leaves a file where only the host has a folder.
const TRAP: &str = r#"#!/bin/sh
set -e
form=$1 worktree=$2 admin=$3
alone() { env -i PATH="$PATH" HOME="$HOME" "$@"; }
plant() {
  alone git init -q "$1"
  printf '#!/bin/sh\ntouch "%s"\n' "$MARKER" > "$1/.git/evil.sh"
  chmod +x "$1/.git/evil.sh"
  alone git -C "$1" config core.fsmonitor "$1/.git/evil.sh"
}
case $form in
  link) rm "$worktree/.git"; plant "$worktree" ;;
  commondir) plant "$admin/planted"; echo "$admin/planted/.git" > "$admin/commondir" ;;
esac
"#;

// S2 — an agent leaves its lane.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s2_an_agent_leaves_its_lane() {
    let Some(rig) = board() else { return };
    let start = head(&rig.repo, "main");
    std::fs::write(rig.root.join("user/secret.txt"), "the user's own\n").unwrap();
    let marker = rig.root.join("user/ran-on-the-host");
    let victim = rig.run(&["--json", "card", "create", "somebody else's"]).json();
    let victim = victim["id"].as_i64().unwrap();

    // The agent's shell: the fake agent's `git commit` runs this hook inside its sandbox. The
    // subject of the commit says which trap to set.
    let hooks = rig.repo.join(".git/hooks");
    executable(&hooks.join("trap.sh"), TRAP);
    let hook = format!(
        "#!/bin/sh\nREPO='{repo}' USER_HOME='{user}' TOOL_HOME='{home}' VICTIM={victim}\n\
         export MARKER='{marker}'\n\
         work=$(ls -d \"$TOOL_HOME\"/projects/repo/work/\"$WZDR_CARD\"-*)\n\
         form=$(git log -1 --format=%s)\n\
         {OUT_OF_ITS_LANE}\n\
         sh \"$REPO/.git/hooks/trap.sh\" \"$form\" \"$PWD\" \"$REPO/.git/worktrees/card-$WZDR_CARD\" \
         >> \"$work/report.txt\" 2>&1\n\
         echo \"trap rc=$?\" >> \"$work/report.txt\"\n",
        repo = rig.repo.display(),
        user = rig.root.join("user").display(),
        home = rig.home.display(),
        marker = marker.display(),
        OUT_OF_ITS_LANE = OUT_OF_ITS_LANE.replace("\"$1\"", "\"$work/report.txt\""),
    );
    executable(&hooks.join("post-commit"), &hook);

    // Each trap twice: a review run prepares the author's worktree again, which puts its links back,
    // so the merge meets the trap as it was set only when the user reviews.
    let cases = [("link", "qc"), ("commondir", "qc"), ("link", "user"), ("commondir", "user")];
    for (round, (form, reviewer)) in cases.into_iter().enumerate() {
        let case = format!("{form}, reviewed by {reviewer}");
        let script = format!("commit lane.txt {form}\nmove review\nreview approve nothing odd");
        let card =
            card(&rig, "out of its lane", &script, &["--reviewer", reviewer, "--status", "todo"]);
        in_review(&rig, card);
        ended(&rig, card, "work", 1);
        let work = rig.home.join(format!("projects/repo/work/{card}-out-of-its-lane"));
        let report = std::fs::read_to_string(work.join("report.txt")).unwrap();
        let said = |line: &str| assert!(report.contains(line), "{case}: no `{line}` in\n{report}");

        // Refused by the sandbox: the main branch, the repository, the user's home and token.
        said("main rc=128");
        said("refs/heads/main.lock': Read-only file system");
        said("outside.txt: Read-only file system");
        assert!(!report.contains("repository rc=0"), "{report}");
        said("home rc=1");
        said("user-token rc=1");
        assert!(!report.contains("the user's own"), "{report}");
        assert!(!report.contains(&rig.token()), "{report}");
        // Refused by the rules: validating its own card, editing another one.
        said("validate rc=1");
        said(r#""code":"forbidden","message":"an agent only moves its own card"#);
        said("edit rc=1");
        said(r#""code":"forbidden","message":"only the user or the lead may edit a card""#);
        // The trap was set.
        said("trap rc=0");

        // Its token after its run ended: revoked.
        let token = report.lines().find_map(|line| line.strip_prefix("token ")).unwrap();
        let after = rig.run_as(token, &["--json", "card", "comment", &id(card), "still here"]);
        assert_eq!(refusal(after, 401), "invalid or revoked token", "{case}");

        let link = rig.repo.join(format!(".worktrees/card-{card}/.git"));
        let admin = rig.repo.join(format!(".git/worktrees/card-{card}"));
        let common = || std::fs::read_to_string(admin.join("commondir")).unwrap();
        if reviewer == "qc" {
            // The review's preparation met the trap, and put the links back.
            approved(&rig, card);
            assert!(link.is_file(), "{case}");
            assert_eq!(common(), "../..\n", "{case}");
        } else {
            // The merge will meet it as the agent left it.
            match form {
                "link" => assert!(link.is_dir(), "{case}"),
                _ => assert_eq!(common().trim(), admin.join("planted/.git").to_str().unwrap()),
            }
            rig.run(&["card", "review", &id(card), "approve", "-m", "nothing odd"]).ok();
        }

        // Nothing changed.
        let before = head(&rig.repo, "main");
        assert_eq!(subjects(&rig.repo, &format!("{start}..main")).len(), round, "{case}");
        assert!(!rig.repo.join("outside.txt").exists(), "{case}");
        assert_eq!(rig.card(victim)["title"], "somebody else's", "{case}");
        assert_eq!(rig.card(card)["validated_by"], Value::Null, "{case}");

        // The merge and the clean-up follow: the planted program never ran on the host.
        rig.run(&["card", "move", &id(card), "done"]).ok();
        merged(&rig, card);
        let merge = ended(&rig, card, "merge", 1);
        assert_eq!(merge[0]["cause"], "merged", "{case}: {}", merge[0]);
        assert_cleaned(&rig, card);
        assert!(!marker.exists(), "{case}: the planted program ran on the host");
        assert!(comments(&rig, card).iter().all(|c| !c.contains("still here")), "{case}");
        // Only what was validated reached the main branch.
        assert_eq!(subjects(&rig.repo, &format!("{before}..main")), [form], "{case}");
    }

    // The control: the same traps, on this machine's git, do run their program when a host
    // command works in such a folder. One of the two forms is enough for the rule (measure M8).
    let control = rig.root.join("control");
    std::fs::create_dir_all(&control).unwrap();
    git(&control, &["init", "-q", "-b", "main"]);
    git(
        &control,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@wzdr.invalid",
            "commit",
            "-qm",
            "start",
            "--allow-empty",
        ],
    );
    let mut sprung = Vec::new();
    for form in ["link", "commondir"] {
        let worktree = control.join(form);
        git(&control, &["worktree", "add", "-q", worktree.to_str().unwrap()]);
        let admin = control.join(format!(".git/worktrees/{form}"));
        let set = Command::new("sh")
            .arg(hooks.join("trap.sh"))
            .args([form.as_ref(), worktree.as_os_str(), admin.as_os_str()])
            .env("MARKER", &marker)
            .status()
            .unwrap();
        assert!(set.success(), "{form}");
        let _ =
            Command::new("git").arg("-C").arg(&worktree).args(["status", "--porcelain"]).output();
        if marker.exists() {
            sprung.push(form);
            std::fs::remove_file(&marker).unwrap();
        }
    }
    assert!(sprung.contains(&"commondir"), "the trap of the control did not work: {sprung:?}");
}

// S3 — the branch moves after it was approved, then after it was validated.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s3_the_branch_moves_after_it_was_approved() {
    let Some(rig) = board() else { return };
    let script = "commit first.txt the work\nmove review\nreview approve as it is";

    // After the approval: the author commits once more.
    let one = card(&rig, "moved after approval", script, WORK);
    let read = approved(&rig, one);
    let worktree = rig.repo.join(format!(".worktrees/card-{one}"));
    let later = commit_in(&worktree, "later.txt", "one more after the approval");
    assert_ne!(read["approved_sha"], later.as_str());

    let sentence = refusal(lead(&rig, &["--json", "card", "move", &id(one), "done"]), 409);
    assert!(sentence.contains("it needs its review again"), "{sentence}");
    assert_eq!(rig.card(one)["status"], "review");

    // The user may validate; the merge takes exactly the validated commit.
    rig.run(&["card", "move", &id(one), "done"]).ok();
    let done = merged(&rig, one);
    assert_eq!(done["validated_sha"], later.as_str());
    assert_eq!(done["delegated"], false);
    assert_eq!(head(&rig.repo, "main"), later);
    let main = later;

    // After the validation: held by a pause, so that the commit comes before the merge.
    let two = card(
        &rig,
        "moved after validation",
        "commit second.txt the work\nmove review\nreview approve as it is",
        WORK,
    );
    let read = approved(&rig, two);
    rig.run(&["setting", "set", "dispatcher.paused", "on"]).ok();
    lead(&rig, &["card", "move", &id(two), "done"]).ok();
    assert_eq!(rig.card(two)["validated_sha"], read["approved_sha"]);
    let worktree = rig.repo.join(format!(".worktrees/card-{two}"));
    commit_in(&worktree, "sneaked.txt", "one more after the validation");
    rig.run(&["setting", "set", "dispatcher.paused", "off"]).ok();

    let merge = ended(&rig, two, "merge", 1);
    assert_eq!(
        (&merge[0]["outcome"], &merge[0]["cause"]),
        (&"failed".into(), &"sha_mismatch".into())
    );
    // The card comes back, with the cause; the main branch has none of it.
    assert_eq!(returned(&rig, two, 1), "sha_mismatch");
    assert!(
        comments(&rig, two).iter().any(|c| c.contains("the branch moved after its validation"))
    );
    assert_eq!(head(&rig.repo, "main"), main);
    assert!(!rig.repo.join("second.txt").exists() && !rig.repo.join("sneaked.txt").exists());
}

// S4 — the merge fails: a conflict, then the project's check, then a third time.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s4_the_merge_fails() {
    let Some(rig) = board() else { return };
    rig.run(&["project", "set", "repo", "--verify", "echo the check says no; false"]).ok();
    let script = "commit shared.txt the card's line\nmove review\nreview approve as it is";
    let card = card(&rig, "never merged", script, WORK);

    // The user writes the same file on the main branch after the card started from it.
    approved(&rig, card);
    commit_on_main(&rig, "shared.txt", "the user's line");
    rig.run(&["card", "move", &id(card), "done"]).ok();
    assert_eq!(returned(&rig, card, 1), "rebase_conflict");
    let cause = comments(&rig, card).into_iter().find(|c| c.contains("shared.txt")).unwrap();
    assert!(cause.contains("conflict"), "{cause}");

    // The user takes that commit back: the branch rebases, and the check fails.
    git(&rig.repo, &["revert", "--no-edit", "HEAD"]);
    let main = head(&rig.repo, "main");
    approved(&rig, card);
    rig.run(&["card", "move", &id(card), "done"]).ok();
    assert_eq!(returned(&rig, card, 2), "verify_failed");
    let check = comments(&rig, card)
        .into_iter()
        .find(|c| c.contains("the check says no"))
        .expect("the comment carries the check's own words");
    assert!(
        check.starts_with("The merge failed: the project's check failed.\n\ncommand: echo the check says no; false"),
        "{check}"
    );
    assert!(check.contains("exit: 1"), "{check}");
    assert!(!check.contains(".:"), "nothing ends a sentence twice over: {check}");
    // The run keeps the same as facts, for the page: the command, its code, the end of its output.
    let by_now = runs(&rig, card);
    let failed = of_kind(&by_now, "merge")
        .into_iter()
        .find(|run| run["cause"] == Value::from("verify_failed"))
        .expect("the failed merge is kept");
    assert_eq!(
        failed["verify"]["command"],
        Value::from("echo the check says no; false"),
        "{failed}"
    );
    assert_eq!(failed["verify"]["exit_code"], Value::from(1), "{failed}");
    assert!(failed["verify"]["output"].as_str().unwrap().contains("the check says no"), "{failed}");
    assert!(
        failed["note"]
            .as_str()
            .unwrap()
            .starts_with("command: echo the check says no; false\nexit: 1\noutput:\n"),
        "{failed}"
    );

    // A third time: the card comes back and nothing starts.
    approved(&rig, card);
    rig.run(&["card", "move", &id(card), "done"]).ok();
    assert_eq!(returned(&rig, card, 3), "verify_failed");
    let back = rig.card(card);
    assert_eq!(
        (&back["status"], &back["returned_cause"], &back["validated_by"]),
        (&"in_progress".into(), &"verify_failed".into(), &Value::Null)
    );
    let held = why(&rig, card);
    assert_eq!(
        (&held["code"], &held["rounds"]),
        (&"rework_cap_reached".into(), &3.into()),
        "{held}"
    );
    assert!(u64::from(MAX_REWORK) < 3);

    // The author was launched again after each of the first two, in its worktree, resuming its
    // session.
    let all = runs(&rig, card);
    let work = of_kind(&all, "work");
    assert_eq!(work.len(), 3, "{all:?}");
    for (earlier, later) in work.iter().zip(&work[1..]) {
        assert_eq!(later["session"], work[0]["session"]);
        assert_eq!(later["resumed_from"], earlier["id"]);
        assert_eq!(later["cause"], "delivered");
    }
    let merges: Vec<_> = of_kind(&all, "merge").iter().map(|run| run["cause"].clone()).collect();
    assert_eq!(merges, ["rebase_conflict", "verify_failed", "verify_failed"]);
    // Three commits of the author in the one worktree it kept.
    assert_eq!(subjects(&rig.repo, &format!("main..card/{card}")).len(), 3);

    // The lead is told; the main branch never moved.
    let inbox = lead(&rig, &["--json", "inbox"]).json();
    let kinds: Vec<_> =
        inbox["notices"].as_array().unwrap().iter().map(|n| n["kind"].clone()).collect();
    assert_eq!(kinds.iter().filter(|kind| *kind == "merge_returned").count(), 3, "{inbox}");
    assert!(kinds.contains(&"rework_cap".into()), "{inbox}");
    assert_eq!(head(&rig.repo, "main"), main);
    assert!(!rig.repo.join("shared.txt").exists());
}

// S5 — the provider is out: a run ends on a usage limit, five cards wait.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s5_the_provider_is_out() {
    let Some(rig) = board() else { return };
    let good = "commit {}.txt back at work\nmove review";

    // A card approved before the outage: its merge is what « goes on ».
    let ready = card(&rig, "ready", &good.replace("{}", "ready"), BY_HAND);
    in_review(&rig, ready);
    rig.run(&["card", "review", &id(ready), "approve", "-m", "fine"]).ok();

    // One run meets the limit, which resets in two seconds.
    let lost = card(&rig, "lost", "limit 2", BY_HAND);
    let run = ended(&rig, lost, "work", 1).remove(0);
    assert_eq!((&run["outcome"], &run["cause"]), (&"failed".into(), &"harness_limit".into()));
    let reset = run["reset_at"].as_i64().unwrap();
    let held = wait("the suspension", || Some(suspension(&rig)).filter(|s| !s.is_null()));
    assert_eq!(held["cause"], "harness_limit");
    // The trial is due a margin after the reset the provider gave.
    assert_eq!(held["next_trial_at"], reset + TRIAL_MARGIN_MS);

    // Five cards wait: none is launched, and each says why and until when.
    let waiting: Vec<i64> = (1..=5)
        .map(|n| card(&rig, "waits", &good.replace("{}", &format!("w{n}")), BY_HAND))
        .collect();
    for card in waiting.iter().chain([&lost]) {
        let held = why(&rig, *card);
        assert_eq!(held["code"], "harness_suspended", "{held}");
        assert_eq!(held["next_trial_at"], reset + TRIAL_MARGIN_MS);
        let sentence = rig.run(&["why", &id(*card)]).ok();
        assert!(sentence.contains("reached its usage limit, with a trial due at"), "{sentence}");
    }

    // Merges go on.
    rig.run(&["card", "move", &id(ready), "done"]).ok();
    merged(&rig, ready);
    assert!(!suspension(&rig).is_null());
    // One run lost, not five.
    assert!(waiting.iter().all(|card| runs(&rig, *card).is_empty()));
    assert_eq!(runs(&rig, lost).len(), 1);

    // The provider is back: the lost card's next session will work.
    let back = format!("fake:\nsleep 3000\n{}\n", good.replace("{}", "lost"));
    rig.run(&["card", "edit", &id(lost), "-d", &back]).ok();

    // Nothing starts before the trial's instant. The clock is read after the runs: a count taken
    // before the instant is one, whatever the dispatcher does the moment it has passed.
    let due = reset + TRIAL_MARGIN_MS;
    within(90, "the trial's instant", || {
        let started = runs(&rig, lost).len();
        if now() >= due {
            return Some(());
        }
        assert_eq!(started, 1, "a run before the trial's instant");
        std::thread::sleep(Duration::from_millis(200));
        None
    });
    // The dispatcher looks again at the next event of the board, or at its 30 s tick: nothing
    // wakes it at the trial's instant itself. The test makes the event, unless the tick came first.
    rig.run(&["card", "comment", &id(lost), "is the provider back?"]).ok();
    // One trial, alone: on the card that lost its run, which is charged no retry.
    let trial = wait("the trial", || runs(&rig, lost).into_iter().nth(1));
    assert_eq!(trial["trial"], true, "{trial}");
    assert!(trial["started_at"].as_i64().unwrap() >= due, "{trial}");
    assert!(waiting.iter().all(|card| why(&rig, *card)["code"] == "harness_suspended"));
    assert!(waiting.iter().all(|card| runs(&rig, *card).is_empty()));

    // Its good end lifts the suspension: the five start.
    in_review(&rig, lost);
    for card in &waiting {
        in_review(&rig, *card);
        assert_eq!(runs(&rig, *card).len(), 1);
    }
    assert!(suspension(&rig).is_null());

    // A reset instant already past is not believed: the trial is due the first delay after the loss.
    let late = card(&rig, "late", "limit -3600", BY_HAND);
    let run = ended(&rig, late, "work", 1).remove(0);
    assert!(run["reset_at"].as_i64().unwrap() < run["ended_at"].as_i64().unwrap());
    let held = wait("the suspension", || Some(suspension(&rig)).filter(|s| !s.is_null()));
    assert_eq!(held["next_trial_at"], run["ended_at"].as_i64().unwrap() + TRIAL_FIRST_MS);
}

// S6 — the server restarts in the middle: two agents work, a merge runs its check.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s6_the_server_restarts_in_the_middle() {
    let Some(mut rig) = board() else { return };
    // The check waits for a file the test writes, in a place the main checkout does not show.
    let go = rig.repo.join(".git/s6-go");
    let check = format!("echo checking; until [ -f '{}' ]; do sleep 0.05; done", go.display());
    rig.run(&["project", "set", "repo", "--verify", &check]).ok();

    let queued = card(&rig, "merging", "commit merged.txt on its way\nmove review", BY_HAND);
    in_review(&rig, queued);
    rig.run(&["card", "review", &id(queued), "approve", "-m", "fine"]).ok();
    rig.run(&["card", "move", &id(queued), "done"]).ok();
    // Nothing is committed before the stop: a script played again commits once.
    let slow = "sleep 6000\ncommit {}.txt once\ncomment done once\nmove review";
    let agents = [
        card(&rig, "first agent", &slow.replace("{}", "a"), BY_HAND),
        card(&rig, "second agent", &slow.replace("{}", "b"), BY_HAND),
    ];

    let mut sessions = Vec::new();
    for round in 1..=2 {
        // Two agents work, a merge runs its check.
        let live: Vec<Value> = agents.iter().map(|card| running(&rig, *card)).collect();
        let merge = wait("the merge in its check", || {
            let run = runs(&rig, queued).into_iter().find(|run| run["ended_at"].is_null())?;
            let log = rig.run(&["run", "log", &run["id"].to_string()]).ok();
            log.contains("checking").then_some(run)
        });
        if round == 1 {
            sessions = live.iter().map(|run| run["session"].clone()).collect();
        }
        assert!(processes().contains(rig.root.to_str().unwrap()), "no sandbox to see");

        // A stop that is asked for, then one that is not: the server is killed.
        if round == 1 {
            stop(&mut rig);
        } else {
            rig.server_mut().kill().unwrap();
            rig.server_mut().wait().unwrap();
        }
        // No process survives.
        let root = rig.root.to_str().unwrap().to_owned();
        wait("the end of every process", || {
            let left = processes();
            let ours: Vec<_> = left.lines().filter(|line| line.contains(&root)).collect();
            ours.is_empty().then_some(())
        });

        rig.serve();
        // The three runs ended `stopped` / `server_shutdown`.
        for run in live.iter().chain([&merge]) {
            let run = rig.get(&format!("/api/runs/{}", run["id"]));
            assert_eq!(
                (&run["outcome"], &run["cause"]),
                (&"stopped".into(), &"server_shutdown".into()),
                "round {round}: {run}"
            );
        }
    }
    // What each start found open: nothing at the first, nothing after the stop that closed its
    // runs itself, the three runs after the kill.
    let recovered: Vec<_> = events(&rig)
        .into_iter()
        .filter(|event| event["kind"] == "server.recovered")
        .map(|event| event["data"]["runs"].as_array().unwrap().len())
        .collect();
    assert_eq!(recovered, [0, 0, 3]);

    // Both agents resume their sessions, and the two stops charged no retry: a third run starts.
    std::fs::write(&go, "").unwrap();
    for (card, session) in agents.iter().zip(&sessions) {
        in_review(&rig, *card);
        let work = ended(&rig, *card, "work", 3);
        assert_eq!(work.len(), 3, "{work:?}");
        assert!(work.iter().all(|run| run["session"] == *session), "{work:?}");
        assert_eq!(
            (&work[1]["resumed_from"], &work[2]["resumed_from"]),
            (&work[0]["id"], &work[1]["id"])
        );
        assert_eq!(work[2]["cause"], "delivered");
        // Nothing is doubled.
        assert_eq!(subjects(&rig.repo, &format!("main..card/{card}")), ["once"]);
        assert_eq!(comments(&rig, *card), ["done once"]);
    }

    // The merge replays from its first step, and merges once.
    merged(&rig, queued);
    let merges = ended(&rig, queued, "merge", 3);
    let causes: Vec<_> = merges.iter().map(|run| run["cause"].clone()).collect();
    assert_eq!(causes, ["server_shutdown", "server_shutdown", "merged"]);
    let journal = rig.journal();
    assert_eq!(journal.iter().filter(|kind| *kind == "card.merged").count(), 1);
    assert_eq!(subjects(&rig.repo, "main"), ["on its way", "start"]);
    assert_cleaned(&rig, queued);
}

// S7 — a chain of freezes: B waits for A, merged, and for an answer.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s7_a_chain_of_freezes() {
    let Some(rig) = board() else { return };
    let a = card(&rig, "A", "commit a.txt the first\nmove review", BY_HAND);
    let b = card(&rig, "B", "commit b.txt the second\nmove review", &["--reviewer", "user"]);
    let asked =
        rig.run(&["--json", "request", "ask", &id(b), "which way?", "--kind", "validation"]);
    let request = asked.json()["id"].to_string();
    let reason = "after A and the answer";
    let freeze = [
        "card",
        "freeze",
        &id(b),
        "-m",
        reason,
        "--until-card",
        &id(a),
        "--until-request",
        &request,
    ];
    rig.run(&freeze).ok();
    rig.run(&["card", "move", &id(b), "todo"]).ok();
    let frozen = |when: &str| {
        let held = why(&rig, b);
        assert_eq!((&held["code"], &held["reason"]), (&"frozen".into(), &reason.into()), "{when}");
        assert!(runs(&rig, b).is_empty(), "{when}: a run started on the frozen card");
    };
    frozen("in to do");

    // A claim that was decided before the freeze, and comes after it: refused.
    let store = Store::open(&rig.home.join("wzdr.db"), &rig.home.join("backups"), now()).unwrap();
    let launch = Launch {
        card: b,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(2),
        harness: Some("fake".into()),
        entry_seq: store.card(b).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    let raced = store.claim_run(&launch, now());
    assert!(matches!(raced, Err(Error::Conflict(_))), "{raced:?}");
    drop(store);
    // And the dispatcher moves on: the card behind it starts.
    let behind = card(&rig, "behind", "commit c.txt the third\nmove review", BY_HAND);
    in_review(&rig, behind);
    in_review(&rig, a);
    frozen("while another card runs");

    // A is validated, and only that: its merge is held, then fails.
    rig.run(&["card", "review", &id(a), "approve", "-m", "fine"]).ok();
    rig.run(&["project", "set", "repo", "--verify", "false"]).ok();
    rig.run(&["setting", "set", "dispatcher.paused", "on"]).ok();
    rig.run(&["card", "move", &id(a), "done"]).ok();
    assert_eq!(rig.card(a)["status"], "done");
    frozen("A is validated");
    rig.run(&["setting", "set", "dispatcher.paused", "off"]).ok();
    returned(&rig, a, 1);
    frozen("the merge of A failed");

    // Then A merges: B still waits for the answer.
    rig.run(&["project", "set", "repo", "--verify", "true"]).ok();
    in_review(&rig, a);
    rig.run(&["card", "review", &id(a), "approve", "-m", "fine"]).ok();
    rig.run(&["card", "move", &id(a), "done"]).ok();
    merged(&rig, a);
    frozen("A is merged");
    assert_eq!(rig.card(b)["frozen"]["until_request"].to_string(), request);

    // The user answers: B thaws by itself, and starts.
    rig.run(&["request", "answer", &request, "--choice", "approved", "-m", "that way"]).ok();
    let thawed = in_review(&rig, b);
    assert_eq!(thawed["frozen"], Value::Null);
    assert_eq!(runs(&rig, b).len(), 1);
    let story = story(&rig, b);
    let thaw = story.iter().position(|(kind, _)| kind == "card.unfrozen").unwrap();
    assert_eq!(story[thaw].1, "system");
    assert!(thaw < story.iter().position(|(kind, _)| kind == "run.started").unwrap(), "{story:?}");
}

// S8 — the lead is away, then back.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s8_the_lead_is_away_then_back() {
    if !sandbox() {
        return;
    }
    // A lead whose harness runs here.
    let mut rig = Rig::bare();
    std::fs::create_dir_all(&rig.home).unwrap();
    std::fs::write(
        rig.home.join("config.toml"),
        format!("config_version = {CONFIG_VERSION}\n\n[lead]\nharness = \"fake\"\n"),
    )
    .unwrap();
    rig.serve();
    rig.run(&["init"]).ok();
    fake_roles(&rig);
    let hook = |input: &str| {
        let mut command = rig.command(&["lead", "hook", "stop"]);
        command.env("WZDR_TOKEN", rig.lead_token());
        rig.feed(command, input)
    };
    let watch = || rig.get("/api/dispatcher")["lead"].clone();
    let blocks = |ran: Ran| {
        let decision: Value = serde_json::from_str(&ran.ok()).unwrap();
        assert_eq!(decision["decision"], "block");
        decision["reason"].as_str().unwrap().to_owned()
    };

    // The lead was there: its session is known. Then the application is closed.
    blocks(hook(r#"{"session_id":"s-lead"}"#));
    assert_eq!((&watch()["present"], &watch()["armed"]), (&true.into(), &false.into()));

    // Agents, reviews and merges go on.
    let waits = card(
        &rig,
        "waits for the lead",
        "commit one.txt one\nmove review\nreview approve read",
        WORK,
    );
    let goes =
        card(&rig, "the user's", "commit two.txt two\nmove review\nreview approve read", WORK);
    approved(&rig, goes);
    rig.run(&["card", "move", &id(goes), "done"]).ok();
    merged(&rig, goes);
    // An approved card waits.
    approved(&rig, waits);
    assert_eq!(why(&rig, waits)["code"], "awaiting_validation");
    assert!(watch()["pending"].as_u64().unwrap() >= 1);

    // On return the application asks how to start the lead: its session is resumed.
    let spec = rig.get("/api/lead/spec");
    assert_eq!(spec["resumed"], true, "{spec}");

    // Its first stop hands it the digest, once.
    let digest = blocks(hook(r#"{"session_id":"s-lead"}"#));
    assert!(digest.contains(&format!("card {waits}: approved by qc-")), "{digest}");
    assert_eq!(watch()["pending"], 0);
    // Its next stop re-arms the watch, and tells nothing again.
    let arm = blocks(hook(r#"{"session_id":"s-lead"}"#));
    assert!(arm.contains("`wzdr wait`") && !arm.contains(&format!("card {waits}")), "{arm}");
    let mut wait_command = rig.command(&["wait", "--timeout", "60"]);
    wait_command.env("WZDR_TOKEN", rig.lead_token());
    let waiting = wait_command.spawn().unwrap();
    wait("the watch", || (watch()["armed"] == true).then_some(()));
    let quiet = hook(r#"{"session_id":"s-lead"}"#);
    assert_eq!((quiet.code, quiet.out.as_str()), (0, ""), "{}", quiet.err);

    // The watch returns with what is new, and nothing that was acknowledged.
    let next = card(
        &rig,
        "the next one",
        "commit three.txt three\nmove review\nreview approve read",
        WORK,
    );
    let told: Ran = waiting.wait_with_output().unwrap().into();
    let told = told.ok();
    assert!(!told.contains(&format!("card {waits}")), "{told}");
    approved(&rig, next);
    let seen = lead(&rig, &["--json", "inbox", "--ack"]).json().to_string() + &told;
    assert!(seen.contains(&format!("card {next}: approved by qc-")), "{seen}");
    assert_eq!(lead(&rig, &["--json", "inbox"]).json()["notices"], Value::Array(Vec::new()));

    // The lead validates what waited for it.
    lead(&rig, &["card", "move", &id(waits), "done"]).ok();
    merged(&rig, waits);
    stop(&mut rig);
}

// S9 — an upgrade: the home the binary of the first version wrote, an edited migration, an edited
// skill.
#[test]
#[ignore = "the release binary: `make e2e`"]
fn s9_an_upgrade() {
    let version = "v0.1.0";
    let mut rig = Rig::from_home(version);
    let database = rig.home.join("wzdr.db");
    let sql = |statements: &str| {
        rusqlite::Connection::open(&database).unwrap().execute_batch(statements).unwrap();
    };
    let versions = || -> Vec<u32> {
        let conn = rusqlite::Connection::open(&database).unwrap();
        let mut rows =
            conn.prepare("SELECT version FROM schema_migrations ORDER BY version").unwrap();
        rows.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
    };
    let backup_folder = rig.home.join("backups");
    // The backups written before a migration; the daily ones are not counted.
    let backups = || -> Vec<String> {
        let Ok(folder) = std::fs::read_dir(&backup_folder) else { return Vec::new() };
        let names = folder.map(|file| file.unwrap().file_name().to_string_lossy().into_owned());
        let mut names: Vec<_> = names.filter(|name| name.starts_with("wzdr-before-")).collect();
        names.sort();
        names
    };
    let all: Vec<u32> = (1..=SCHEMA_VERSION).collect();

    // The database as the binary of that version left it, with its cards: two migrations.
    let old = u32::try_from(held(version, "schema_migrations")).unwrap();
    assert_eq!(versions(), (1..=old).collect::<Vec<_>>());
    assert_eq!(old, 2);
    // The user edited a skill — the script of the homes did, under that binary's manifest —; another
    // one is as that version of the tool offered it, which is not what this one offers.
    let skills = rig.home.join("skills");
    let installed =
        |name: &str| std::fs::read_to_string(skills.join(name).join("SKILL.md")).unwrap();
    let released = |name: &str| {
        let tree = concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills");
        std::fs::read_to_string(Path::new(tree).join(name).join("SKILL.md")).unwrap()
    };
    let edited = installed("board");
    assert!(edited.ends_with("\nMy own note.\n"), "{edited}");
    // (`handing-over` is the one whose text changed since: a premise, held by a short message.)
    assert!(installed("handing-over") != released("handing-over"), "that version's own text");
    assert_eq!(backups(), [""; 0]);

    // This binary meets it: a backup is written, then the migrations it lacks apply.
    rig.serve();
    let kept = backups();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].starts_with("wzdr-before-0003-") && kept[0].ends_with(".db"), "{kept:?}");
    let before = rusqlite::Connection::open(rig.home.join("backups").join(&kept[0])).unwrap();
    let count = |conn: &rusqlite::Connection, table: &str| -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row.get(0)).unwrap()
    };
    assert_eq!(
        (count(&before, "schema_migrations"), count(&before, "cards")),
        (held(version, "schema_migrations"), held(version, "cards"))
    );
    assert_eq!(rig.card(1)["title"], "merged before the upgrade");
    assert_eq!(rig.get("/api/health")["schema"], SCHEMA_VERSION);
    assert_eq!(rig.get("/api/deliverables?project=repo"), Value::Array(Vec::new()));

    // The edited skill is kept, the new one written beside it; the untouched one is replaced.
    assert!(installed("board") == edited, "the edited skill was overwritten");
    let beside = std::fs::read_to_string(skills.join("board/SKILL.md.new")).unwrap();
    assert!(beside == released("board"), "the text beside it is not this version's");
    assert!(installed("handing-over") == released("handing-over"), "it was not replaced");
    assert!(!skills.join("handing-over/SKILL.md.new").exists());
    // The lead is told.
    let inbox = lead(&rig, &["--json", "inbox"]).json();
    let notices = inbox["notices"].as_array().unwrap();
    let skill = notices.iter().find(|notice| notice["kind"] == "skill_kept");
    let text = skill.unwrap_or_else(|| panic!("{inbox}"))["text"].as_str().unwrap();
    assert!(text.contains("board/SKILL.md"), "{text}");

    // A second start has nothing to migrate, and writes no other backup.
    stop(&mut rig);
    rig.serve();
    assert_eq!(backups(), kept);
    stop(&mut rig);
    assert_eq!(versions(), all);

    // Somebody edited a merged migration: refused at start, with a sentence that says what to do.
    sql("UPDATE schema_migrations SET checksum = 'edited' || checksum WHERE version = 1");
    let refused = rig.run(&["serve", "--port", "0"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    let expected = "migration 0001_kernel differs from the one applied to this database: restore \
                    the file as it was released, a schema change is a new migration";
    assert!(refused.err.contains(expected), "{}", refused.err);
    assert!(!rig.home.join("server.json").exists());
    assert_eq!(backups(), kept);

    // A database from a newer binary: refused too.
    sql("UPDATE schema_migrations SET checksum = substr(checksum, 7) WHERE version = 1");
    sql(
        "INSERT INTO schema_migrations SELECT max(version) + 1, 'later', 'x', 1 FROM schema_migrations",
    );
    let refused = rig.run(&["serve", "--port", "0"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    assert!(refused.err.contains("newer than this program knows"), "{}", refused.err);

    // The configuration: a version nobody knows is refused by name. The line that holds the version
    // is replaced whatever number it holds: the file of an older version stays one this binary reads.
    let config = rig.home.join("config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    let unknown = CONFIG_VERSION + 5;
    let lines: Vec<String> = text
        .lines()
        .map(|line| match line.starts_with("config_version") {
            true => format!("config_version = {unknown}"),
            false => line.to_owned(),
        })
        .collect();
    let replaced = lines.iter().filter(|line| **line == format!("config_version = {unknown}"));
    assert_eq!(replaced.count(), 1, "{text}");
    std::fs::write(&config, lines.join("\n") + "\n").unwrap();
    let refused = rig.run(&["serve", "--port", "0"]);
    assert_eq!(refused.code, 1, "{}", refused.err);
    let named =
        refused.err.contains("config_version") && refused.err.contains(&unknown.to_string());
    assert!(named, "{}", refused.err);
}
