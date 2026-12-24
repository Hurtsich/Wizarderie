#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The merge queue (plan §9.4, §9.5): cards are committed and validated through the store, and the
//! check command is a shell line. A merge passes through the sandbox, so every test but those that
//! call the queue on a board without one needs bubblewrap.

mod support;

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use support::{Rig, git, sandbox, wait};
use wzdr_core::config::Config;
use wzdr_core::dispatch::plan;
use wzdr_core::model::{
    Actor, CardId, EndCause, MergeMode, NewCard, NewFreeze, NewProject, Outcome, ProjectPatch, Run,
    RunKind, SandboxMode, Status, Usage,
};
use wzdr_core::ports::EnginePort;
use wzdr_core::rules::MAX_DESCRIPTION;
use wzdr_core::snapshot::{Launch, Why};
use wzdr_engine::{Ctx, Engine, EngineConfig, EngineHandle, merge};
use wzdr_git::{Repo, Workspace};
use wzdr_harness::{HarnessSet, HostEnv};
use wzdr_sandbox::{Backend, detect};
use wzdr_store::{Claimed, RunEnding};

// ---- a board with work to merge ----------------------------------------------------------------

/// A rig whose merges can run. `None`, with the reason printed, on a machine with no sandbox when
/// the tests are allowed to skip: a merge has no role whose `sandbox = off` would let it through.
fn bwrap_rig() -> Option<Rig> {
    sandbox().then(Rig::new)
}

fn repo(rig: &Rig) -> Repo {
    Repo::open(&rig.repo, "main").unwrap()
}

fn workspace(rig: &Rig, card: CardId) -> Workspace {
    repo(rig).workspace(card, &rig.home.join("objects"))
}

/// A card nothing launches on, with its branch, store and worktree.
fn prepared(rig: &Rig) -> CardId {
    let card = rig.card_in(Status::Backlog, "user");
    let repo = repo(rig);
    repo.ensure_excluded().unwrap();
    repo.prepare(&workspace(rig, card)).unwrap();
    card
}

/// A commit in the card's worktree, made the way its agent makes it.
fn commit(rig: &Rig, card: CardId, file: &str, content: &str) -> String {
    let ws = workspace(rig, card);
    fs::write(ws.path.join(file), content).unwrap();
    let env = repo(rig).work_mounts(&ws, "worker").env;
    for args in [&["add", "-f", file][..], &["commit", "-qm", file]] {
        let out = Command::new("git").arg("-C").arg(&ws.path).envs(env.clone()).args(args).output();
        let out = out.unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
    repo(rig).tip(card).unwrap().unwrap()
}

fn validate(rig: &Rig, card: CardId) {
    let tip = repo(rig).tip(card).unwrap();
    rig.store.move_card(&Actor::Human, card, Status::Done, None, tip.as_deref(), 6).unwrap();
}

/// A validated card with one commit that adds `file`.
fn validated(rig: &Rig, file: &str) -> CardId {
    let card = prepared(rig);
    commit(rig, card, file, "work\n");
    validate(rig, card);
    card
}

fn verify(rig: &Rig, command: &str) {
    let patch = ProjectPatch {
        merge_mode: None,
        name: None,
        main_branch: None,
        verify_cmd: Some(command.to_owned()),
        description: None,
        status: None,
    };
    rig.store.update_project(&Actor::Human, "demo", &patch, 7).unwrap();
}

fn main_sha(rig: &Rig) -> String {
    git(&rig.repo, &["rev-parse", "main"])
}

/// A commit of the user on the main branch.
fn commit_main(rig: &Rig, file: &str, content: &str) {
    fs::write(rig.repo.join(file), content).unwrap();
    git(&rig.repo, &["add", file]);
    git(&rig.repo, &["commit", "-qm", file]);
}

/// Nothing of the card is left in the repository nor in the tool's home.
fn assert_cleaned(rig: &Rig, card: CardId) {
    let ws = workspace(rig, card);
    assert!(!ws.path.exists(), "the worktree stays");
    assert!(!ws.objects.exists(), "the store stays");
    assert_eq!(repo(rig).tip(card).unwrap(), None, "the branch stays");
    assert!(!alternates(rig).contains(&ws.objects.display().to_string()));
    assert!(!rig.home.join(format!("merge/merge-{card}")).exists());
}

fn alternates(rig: &Rig) -> String {
    fs::read_to_string(rig.repo.join(".git/objects/info/alternates")).unwrap_or_default()
}

/// Panics when an object the repository needs is missing.
fn fsck(rig: &Rig) {
    git(&rig.repo, &["fsck", "--connectivity-only"]);
}

fn event(rig: &Rig, card: CardId, kind: &str) -> Option<serde_json::Value> {
    let events = rig.store.events_after(0, usize::MAX).unwrap();
    events.into_iter().find(|e| e.card_id == Some(card) && e.kind == kind).map(|e| e.data)
}

/// The card's first run, once over.
async fn first_end(rig: &Rig, card: CardId) -> Run {
    let run = rig.run(card, 0).await;
    rig.ended(run.id).await
}

/// One start of the engine, until the card's first run is over.
async fn merged_once(rig: &Rig, card: CardId) -> Run {
    let engine = rig.start();
    let run = first_end(rig, card).await;
    engine.shutdown().await;
    run
}

fn end(run: &Run) -> (Option<Outcome>, Option<EndCause>) {
    (run.outcome, run.cause)
}

fn note(run: &Run) -> &str {
    run.note.as_deref().unwrap_or_default()
}

/// The card is back with its author for `cause`.
fn assert_returned(rig: &Rig, card: CardId, cause: EndCause) {
    let held = rig.load(card);
    assert_eq!(held.status, Status::InProgress);
    assert_eq!((held.returned_cause, held.rework_rounds), (Some(cause), 1));
    assert_eq!((held.validated_sha, held.merged_sha), (None, None));
    let said = rig.store.comments(card).unwrap();
    assert!(said.iter().any(|c| c.author == "system"
        && c.body.contains(&format!("The merge failed: {}.", cause.phrase()))));
}

/// The card still waits for its merge: nothing was sent back.
fn assert_kept(rig: &Rig, card: CardId) {
    let held = rig.load(card);
    assert_eq!((held.status, held.returned_cause, held.merged_sha), (Status::Done, None, None));
}

// ---- the queue called by hand ------------------------------------------------------------------

fn context(rig: &Rig, backend: Backend) -> Arc<Ctx> {
    let host = HostEnv {
        home: rig.home.clone(),
        self_exe: std::env::current_exe().unwrap(),
        path: Vec::new(),
        program_override: None,
        auth_mode: None,
    };
    let harnesses = HarnessSet::standard(false);
    let home = rig.home.clone();
    Arc::new(Ctx::new(rig.store.clone(), harnesses, home, Rig::config(), backend, host))
}

fn claim(rig: &Rig, card: CardId) -> Claimed {
    let launch = Launch {
        card,
        kind: RunKind::Merge,
        role: None,
        instance: None,
        harness: None,
        entry_seq: rig.load(card).entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    rig.store.claim_run(&launch, 8).unwrap()
}

fn ending(cause: EndCause) -> RunEnding {
    RunEnding {
        cause,
        note: None,
        verify: None,
        reset_at: None,
        head_sha: None,
        usage: Usage::default(),
    }
}

// ---- the numbered tests ------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn t1_a_validated_card_is_merged_and_cleaned() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let started = main_sha(&rig);
    let run = merged_once(&rig, card).await;

    assert_eq!(end(&run), (Some(Outcome::Succeeded), Some(EndCause::Merged)), "{}", note(&run));
    assert_eq!(git(&rig.repo, &["show", "main:feature.txt"]), "work");
    assert_eq!(rig.load(card).merged_sha.as_deref(), Some(main_sha(&rig).as_str()));
    let merged = event(&rig, card, "card.merged").unwrap();
    assert_eq!(merged["files"], serde_json::json!(["feature.txt"]));
    assert_eq!(merged["base"], serde_json::json!(started));
    assert_cleaned(&rig, card);
    fsck(&rig);
}

#[tokio::test(flavor = "multi_thread")]
async fn t2_nothing_ahead_is_nothing_to_merge() {
    let Some(rig) = bwrap_rig() else { return };
    let card = prepared(&rig);
    validate(&rig, card);
    let claimed = claim(&rig, card);
    let id = claimed.run.id;
    merge::run(context(&rig, detect()), claimed).await;

    let run = rig.store.run(id).unwrap();
    assert_eq!(end(&run), (Some(Outcome::Succeeded), Some(EndCause::NothingToMerge)));
    assert_eq!(rig.load(card).merged_sha.as_deref(), Some(""));
    assert_cleaned(&rig, card);

    // With no worktree there is nothing to look at, so no sandbox is needed.
    let card = rig.card_in(Status::Backlog, "user");
    validate(&rig, card);
    let claimed = claim(&rig, card);
    let id = claimed.run.id;
    let none = Backend::Unavailable { detail: "no program".into() };
    merge::run(context(&rig, none), claimed).await;

    assert_eq!(rig.store.run(id).unwrap().cause, Some(EndCause::NothingToMerge));
    assert_cleaned(&rig, card);
}

#[tokio::test(flavor = "multi_thread")]
async fn t3_an_uncommitted_file_returns_the_card() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    fs::write(workspace(&rig, card).path.join("forgotten.txt"), "not committed\n").unwrap();
    let before = main_sha(&rig);
    let run = merged_once(&rig, card).await;

    assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::DirtyWorktree)), "{}", note(&run));
    assert_returned(&rig, card, EndCause::DirtyWorktree);
    assert_eq!(main_sha(&rig), before);
    assert!(workspace(&rig, card).path.join("forgotten.txt").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn t4_a_branch_that_moved_after_validation_returns_the_card() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    commit(&rig, card, "later.txt", "after the validation\n");
    let before = main_sha(&rig);
    let run = merged_once(&rig, card).await;

    assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::ShaMismatch)), "{}", note(&run));
    assert_returned(&rig, card, EndCause::ShaMismatch);
    assert_eq!(main_sha(&rig), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn t5_a_conflict_names_the_file_and_leaves_the_worktree_clean() {
    let Some(rig) = bwrap_rig() else { return };
    let card = prepared(&rig);
    commit(&rig, card, "README.md", "the card's\n");
    validate(&rig, card);
    commit_main(&rig, "README.md", "the user's\n");
    let before = main_sha(&rig);
    let run = merged_once(&rig, card).await;

    assert_eq!(
        end(&run),
        (Some(Outcome::Failed), Some(EndCause::RebaseConflict)),
        "{}",
        note(&run)
    );
    assert!(note(&run).contains("README.md"));
    assert_returned(&rig, card, EndCause::RebaseConflict);
    assert_eq!(git(&workspace(&rig, card).path, &["status", "--porcelain"]), "");
    assert_eq!(main_sha(&rig), before);
    assert!(!rig.home.join(format!("merge/merge-{card}")).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn t6_a_failed_check_returns_the_card_with_the_tail_of_its_output() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let command = "seq 1 100; echo the-last-words >&2; false";
    verify(&rig, command);
    let before = main_sha(&rig);
    let run = merged_once(&rig, card).await;

    assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::VerifyFailed)), "{}", note(&run));
    assert_returned(&rig, card, EndCause::VerifyFailed);

    // The run keeps the check as facts: the command, the code it ended with, the end of its
    // output. A page says them in its own language; the note says them as lines.
    let facts = run.verify.as_ref().unwrap();
    assert_eq!(facts.command, command);
    assert_eq!(facts.exit_code, Some(1));
    assert!(facts.output.contains("the-last-words"), "{}", facts.output);
    // Forty lines: 39 numbers and the last words.
    assert_eq!(facts.output.lines().next(), Some("62"), "{}", facts.output);
    assert_eq!(facts.output.lines().count(), 40, "{}", facts.output);
    assert_eq!(note(&run), format!("command: {command}\nexit: 1\noutput:\n{}", facts.output));
    assert!(!note(&run).contains(".:"), "nothing ends a sentence twice over");

    // The author hears the same: the cause's sentence once, then the facts as lines.
    let said = rig.store.comments(card).unwrap().pop().unwrap().body;
    assert!(
        said.starts_with(
            "The merge failed: the project's check failed.\n\n```\ncommand: seq 1 100"
        ),
        "{said}"
    );
    assert!(said.contains("the-last-words"), "{said}");
    assert_eq!(main_sha(&rig), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn t06_a_check_that_says_nothing_still_says_its_command_and_code() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    verify(&rig, "false");
    let run = merged_once(&rig, card).await;

    assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::VerifyFailed)), "{}", note(&run));
    let facts = run.verify.as_ref().unwrap();
    assert_eq!((facts.command.as_str(), facts.exit_code), ("false", Some(1)));
    assert_eq!(facts.output, "", "the check said nothing");
    assert_eq!(note(&run), "command: false\nexit: 1\noutput:\n(no output)");
    let said = rig.store.comments(card).unwrap().pop().unwrap().body;
    assert!(said.ends_with("output:\n(no output)\n```"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn t7_a_check_past_its_ceiling_is_the_machine_s_failure() {
    let Some(rig) = bwrap_rig() else { return };
    rig.setting("merge.verify_max_secs", "1");
    let card = validated(&rig, "feature.txt");
    verify(&rig, "sleep 5");
    let run = merged_once(&rig, card).await;

    assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::Timeout)), "{}", note(&run));
    assert_kept(&rig, card);
}

#[tokio::test(flavor = "multi_thread")]
async fn t8_the_check_sees_neither_the_user_s_home_nor_a_writable_repository() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let secret = rig.root.join("secret");
    fs::write(&secret, "not for the branch\n").unwrap();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let private = fs::read_dir(&home).unwrap().flatten().map(|e| e.path()).find(|p| p.is_file());
    let private = private.unwrap_or_else(|| secret.clone());
    // Each line must hold for the check to pass. The last two say that it ran where it should.
    verify(
        &rig,
        &format!(
            "set -e\n! touch {repo}/escaped\n! touch {repo}/.git/escaped\n! cat '{secret}'\n\
             ! cat '{private}'\ntouch built\ngit log --oneline -1",
            repo = rig.repo.display(),
            secret = secret.display(),
            private = private.display(),
        ),
    );
    let run = merged_once(&rig, card).await;

    assert_eq!(end(&run), (Some(Outcome::Succeeded), Some(EndCause::Merged)), "{}", note(&run));
    assert!(!rig.repo.join("escaped").exists() && !rig.repo.join(".git/escaped").exists());
}

/// A check that says it is there, then waits to be let go: once for each time the merge runs it.
fn held_check(work: &Path) -> String {
    format!(
        "n=$(ls {w} | grep -c '^up-'); touch {w}/up-$n; while [ ! -e {w}/go-$n ]; do sleep 0.05; done",
        w = work.display()
    )
}

/// git names a worktree's admin folder after its path, with a number when the name is taken: the
/// merge's worktree must not take the name another card's worktree is bound to (1, then 11).
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_does_not_take_another_card_s_admin_folder() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let work = rig.work(card);
    verify(&rig, &held_check(&work));
    let engine = rig.start();
    wait("the check", || work.join("up-0").exists().then_some(())).await;

    // The other card starts while this one is being checked.
    repo(&rig).prepare(&workspace(&rig, card * 10 + 1)).unwrap();

    fs::write(work.join("go-0"), "").unwrap();
    let run = first_end(&rig, card).await;
    assert_eq!(run.cause, Some(EndCause::Merged), "{}", note(&run));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t9_a_main_branch_that_moves_is_checked_again_once() {
    for moves in [1, 2] {
        let Some(rig) = bwrap_rig() else { return };
        let card = validated(&rig, "feature.txt");
        let work = rig.work(card);
        verify(&rig, &held_check(&work));
        let engine = rig.start();
        for attempt in 0..2 {
            let up = work.join(format!("up-{attempt}"));
            wait("the check", || up.exists().then_some(())).await;
            if attempt < moves {
                commit_main(&rig, &format!("other-{attempt}.txt"), "meanwhile\n");
            }
            fs::write(work.join(format!("go-{attempt}")), "").unwrap();
        }
        let run = first_end(&rig, card).await;
        if moves == 1 {
            assert_eq!(run.cause, Some(EndCause::Merged), "{}", note(&run));
            assert_eq!(git(&rig.repo, &["show", "main:feature.txt"]), "work");
            assert_eq!(git(&rig.repo, &["show", "main:other-0.txt"]), "meanwhile");
        } else {
            assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::MainMoved)));
            assert_kept(&rig, card);
        }
        engine.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn t10_an_uncommitted_change_of_the_user_holds_the_merge() {
    let Some(rig) = bwrap_rig() else { return };
    let card = prepared(&rig);
    commit(&rig, card, "README.md", "the card's\n");
    validate(&rig, card);
    fs::write(rig.repo.join("README.md"), "the user is writing\n").unwrap();
    let before = main_sha(&rig);
    let run = merged_once(&rig, card).await;

    assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::Workspace)), "{}", note(&run));
    assert!(note(&run).contains("README.md"));
    assert_kept(&rig, card);
    assert_eq!(main_sha(&rig), before);
    assert_eq!(fs::read_to_string(rig.repo.join("README.md")).unwrap(), "the user is writing\n");
}

/// A card frozen until `card` is merged.
fn waiting_for(rig: &Rig, card: CardId) -> CardId {
    let waiting = rig.card_in(Status::Backlog, "user");
    let freeze = NewFreeze {
        reason: "after the other".into(),
        until_cards: vec![card],
        until_request: None,
    };
    rig.store.freeze_card(&Actor::Human, waiting, &freeze, 7).unwrap();
    waiting
}

#[tokio::test(flavor = "multi_thread")]
async fn t11_a_merge_thaws_what_waited_for_it() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let waiting = waiting_for(&rig, card);
    merged_once(&rig, card).await;

    assert_eq!(rig.load(waiting).frozen, None);
    assert_eq!(event(&rig, waiting, "card.unfrozen").unwrap()["auto"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn t12_one_merge_at_a_time_per_project() {
    let Some(rig) = bwrap_rig() else { return };
    let first = validated(&rig, "first.txt");
    let second = validated(&rig, "second.txt");
    let release = rig.repo.join("release");
    verify(&rig, &format!("while [ ! -e {} ]; do sleep 0.05; done", release.display()));
    let engine = rig.start();

    rig.run(first, 0).await;
    let why = plan(&engine.snapshot().unwrap()).why;
    assert_eq!(why[&second], Why::MergeQueued { behind: first });
    assert!(rig.store.runs(Some(second), false).unwrap().is_empty());
    fs::write(&release, "").unwrap();
    let (one, two) = (first_end(&rig, first).await, first_end(&rig, second).await);
    engine.shutdown().await;

    assert_eq!((one.cause, two.cause), (Some(EndCause::Merged), Some(EndCause::Merged)));
    let first_sha = rig.load(first).merged_sha.unwrap();
    assert_eq!(git(&rig.repo, &["rev-parse", "main^"]), first_sha);
    assert_eq!(rig.load(second).merged_sha.unwrap(), main_sha(&rig));
}

#[tokio::test(flavor = "multi_thread")]
async fn t13_what_a_crash_left_after_the_fast_forward_is_finished() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    // A card at work: it has a store too, and is left alone.
    let live = prepared(&rig);
    commit(&rig, live, "wip.txt", "not finished\n");
    // The merge's steps up to the clean-up, which the crash skips.
    let claimed = claim(&rig, card);
    let tip = repo(&rig).tip(card).unwrap().unwrap();
    let before = main_sha(&rig);
    repo(&rig).import(&tip).unwrap();
    repo(&rig).fast_forward(&tip, &before).unwrap();
    rig.store.mark_merged(claimed.run.id, card, &tip, &[], 9).unwrap();
    let left = rig.home.join(format!("merge/merge-{card}"));
    repo(&rig).detach(&left, &tip).unwrap();
    let ctx = context(&rig, detect());
    // A run still open keeps its card.
    assert_eq!(merge::finish_interrupted(&ctx).unwrap(), Vec::<CardId>::new());
    assert!(left.exists() && workspace(&rig, card).path.exists());
    rig.store.end_run(claimed.run.id, &ending(EndCause::ServerShutdown), 10).unwrap();

    assert_eq!(merge::finish_interrupted(&ctx).unwrap(), vec![card]);
    assert_cleaned(&rig, card);
    let ws = workspace(&rig, live);
    assert!(ws.path.join("wip.txt").exists() && ws.objects.exists());
    assert!(alternates(&rig).contains(&ws.objects.display().to_string()));
    fsck(&rig);
}

/// What a crash left under `merge/` is found by its name alone, under today's name and the earlier one.
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_folder_left_alone_is_swept_under_either_name() {
    let Some(rig) = bwrap_rig() else { return };
    let ctx = context(&rig, detect());
    for name in ["merge", "card"] {
        let card = rig.card_in(Status::Backlog, "user");
        let left = rig.home.join(format!("merge/{name}-{card}"));
        repo(&rig).detach(&left, &main_sha(&rig)).unwrap();

        assert_eq!(merge::finish_interrupted(&ctx).unwrap(), vec![card], "{name}");
        assert!(!left.exists(), "{name}");
    }
}

/// The card is merged, and everything of its worktree is still there, `late.txt` included. The lead
/// is told once.
fn assert_worktree_kept(rig: &Rig, card: CardId) {
    let ws = workspace(rig, card);
    assert!(rig.load(card).merged_sha.is_some());
    assert_eq!(fs::read_to_string(ws.path.join("late.txt")).ok().as_deref(), Some("mine\n"));
    assert!(ws.objects.exists(), "the store is gone");
    assert!(repo(rig).tip(card).unwrap().is_some(), "the branch is gone");
    assert!(alternates(rig).contains(&ws.objects.display().to_string()));
    let events = rig.store.events_after(0, usize::MAX).unwrap();
    let told = events.iter().filter(|e| e.kind == "card.worktree_kept").count();
    assert_eq!(told, 1, "the lead is told once");
    let said = rig.store.comments(card).unwrap();
    assert!(said.iter().any(|c| c.author == "system" && c.body.contains(".worktrees/card-")));
    fsck(rig);
}

/// What a crash right after step 7 leaves, with a file written in the author's worktree meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn the_clean_up_of_a_start_keeps_a_worktree_that_holds_unseen_work() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let claimed = claim(&rig, card);
    let tip = repo(&rig).tip(card).unwrap().unwrap();
    let before = main_sha(&rig);
    repo(&rig).import(&tip).unwrap();
    repo(&rig).fast_forward(&tip, &before).unwrap();
    rig.store.mark_merged(claimed.run.id, card, &tip, &[], 9).unwrap();
    rig.store.end_run(claimed.run.id, &ending(EndCause::ServerShutdown), 10).unwrap();
    let late = workspace(&rig, card).path.join("late.txt");
    fs::write(&late, "mine\n").unwrap();
    let ctx = context(&rig, detect());

    for _ in 0..2 {
        assert_eq!(merge::finish_interrupted(&ctx).unwrap(), Vec::<CardId>::new());
        assert_worktree_kept(&rig, card);
    }
    // Moved out of the worktree: the next sweep removes it.
    fs::remove_file(late).unwrap();
    assert_eq!(merge::finish_interrupted(&ctx).unwrap(), vec![card]);
    assert_cleaned(&rig, card);
}

/// A `.git` link rewritten to a repository where everything is committed: the look is at the card's
/// own repository all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_rewritten_before_the_clean_up_does_not_hide_a_file() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let claimed = claim(&rig, card);
    let tip = repo(&rig).tip(card).unwrap().unwrap();
    let before = main_sha(&rig);
    repo(&rig).import(&tip).unwrap();
    repo(&rig).fast_forward(&tip, &before).unwrap();
    rig.store.mark_merged(claimed.run.id, card, &tip, &[], 9).unwrap();
    rig.store.end_run(claimed.run.id, &ending(EndCause::ServerShutdown), 10).unwrap();
    let ws = workspace(&rig, card);
    fs::write(ws.path.join("late.txt"), "mine\n").unwrap();
    fs::remove_file(ws.path.join(".git")).unwrap();
    git(&ws.path, &["init", "-q"]);
    // Its objects go to the card's store, where the sandboxed git looks for them.
    let env = repo(&rig).work_mounts(&ws, "worker").env;
    for args in [&["add", "-A"][..], &["commit", "-qm", "x"]] {
        let out = Command::new("git").arg("-C").arg(&ws.path).envs(env.clone()).args(args).output();
        assert!(out.unwrap().status.success(), "{args:?}");
    }

    merge::finish_interrupted(&context(&rig, detect())).unwrap();

    assert_worktree_kept(&rig, card);
}

/// Cuts short the card's copy of `file` in its store, after a `git gc` of the user left that copy as
/// the only one. Returns what repairs it.
fn damaged(rig: &Rig, card: CardId, file: &str) -> impl FnOnce() + use<> {
    git(&rig.repo, &["gc", "-q"]);
    let id = git(&rig.repo, &["rev-parse", &format!("card/{card}:{file}")]);
    let blob = workspace(rig, card).objects.join(&id[..2]).join(&id[2..]);
    let sound = fs::read(&blob).unwrap();
    fs::set_permissions(&blob, fs::Permissions::from_mode(0o644)).unwrap();
    fs::write(&blob, &sound[..sound.len() / 2]).unwrap();
    move || fs::write(&blob, sound).unwrap()
}

/// What the lead and the user are told of a clean-up that failed.
fn assert_failure_said(rig: &Rig, card: CardId) {
    let events = rig.store.events_after(0, usize::MAX).unwrap();
    let told = events.iter().filter(|e| e.card_id == Some(card) && e.kind == "card.cleanup_failed");
    assert_eq!(told.count(), 1, "the lead is told once");
    let said = rig.store.comments(card).unwrap();
    assert!(said.iter().any(|c| c.author == "system" && c.body.contains("missing or corrupt")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_merged_cards_store_that_cannot_be_packed_is_kept_and_said() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let claimed = claim(&rig, card);
    let tip = repo(&rig).tip(card).unwrap().unwrap();
    let before = main_sha(&rig);
    repo(&rig).import(&tip).unwrap();
    repo(&rig).fast_forward(&tip, &before).unwrap();
    rig.store.mark_merged(claimed.run.id, card, &tip, &[], 9).unwrap();
    rig.store.end_run(claimed.run.id, &ending(EndCause::ServerShutdown), 10).unwrap();
    let repair = damaged(&rig, card, "feature.txt");
    let ctx = context(&rig, detect());

    for _ in 0..2 {
        assert_eq!(merge::finish_interrupted(&ctx).unwrap(), Vec::<CardId>::new());
        assert!(workspace(&rig, card).objects.exists() && workspace(&rig, card).path.exists());
        assert_failure_said(&rig, card);
    }
    repair();
    assert_eq!(merge::finish_interrupted(&ctx).unwrap(), vec![card]);
    assert_cleaned(&rig, card);
    fsck(&rig);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_archived_cards_store_that_cannot_be_packed_is_kept_and_said() {
    let rig = Rig::new();
    let card = archived(&rig, "feature.txt");
    fs::remove_dir_all(workspace(&rig, card).path).unwrap();
    let repair = damaged(&rig, card, "feature.txt");
    let ctx = context(&rig, detect());

    for _ in 0..2 {
        assert_eq!(merge::finish_interrupted(&ctx).unwrap(), Vec::<CardId>::new());
        assert!(workspace(&rig, card).objects.exists());
        assert_failure_said(&rig, card);
    }
    repair();
    assert_eq!(merge::finish_interrupted(&ctx).unwrap(), vec![card]);
    assert!(!workspace(&rig, card).objects.exists());
    fsck(&rig);
}

/// A branch holding nothing the main branch lacks loses nothing when it goes, wherever it was put
/// back to; and a clean-up that stopped after the branch went is finished.
#[tokio::test(flavor = "multi_thread")]
async fn a_branch_with_nothing_of_its_own_does_not_hold_the_clean_up() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    git(&workspace(&rig, card).path, &["reset", "-q", "--hard", "main"]);
    let run = merged_once(&rig, card).await;
    assert_eq!(run.cause, Some(EndCause::NothingToMerge), "{}", note(&run));
    assert_cleaned(&rig, card);

    let card = validated(&rig, "other.txt");
    let claimed = claim(&rig, card);
    let tip = repo(&rig).tip(card).unwrap().unwrap();
    rig.store.mark_merged(claimed.run.id, card, &tip, &[], 9).unwrap();
    rig.store.end_run(claimed.run.id, &ending(EndCause::ServerShutdown), 10).unwrap();
    repo(&rig).discard(&workspace(&rig, card).path).unwrap();
    git(&rig.repo, &["update-ref", "-d", &format!("refs/heads/card/{card}")]);

    assert_eq!(merge::finish_interrupted(&context(&rig, detect())).unwrap(), vec![card]);
    assert_cleaned(&rig, card);
}

/// A file, or a commit, that somebody adds to the author's worktree while the project's check runs.
#[tokio::test(flavor = "multi_thread")]
async fn what_appears_in_the_worktree_during_the_check_stays_after_the_merge() {
    for committed in [false, true] {
        let Some(rig) = bwrap_rig() else { return };
        let card = validated(&rig, "feature.txt");
        let work = rig.work(card);
        verify(&rig, &held_check(&work));
        let engine = rig.start();
        wait("the check", || work.join("up-0").exists().then_some(())).await;
        if committed {
            commit(&rig, card, "late.txt", "mine\n");
        } else {
            fs::write(workspace(&rig, card).path.join("late.txt"), "mine\n").unwrap();
        }
        fs::write(work.join("go-0"), "").unwrap();
        let run = first_end(&rig, card).await;
        engine.shutdown().await;

        assert_eq!(run.cause, Some(EndCause::Merged), "{committed}: {}", note(&run));
        assert_eq!(git(&rig.repo, &["show", "main:feature.txt"]), "work");
        assert_worktree_kept(&rig, card);
        // The merge's run is over: the next sweep looks at the card, and keeps it too.
        merge::finish_interrupted(&context(&rig, detect())).unwrap();
        assert_worktree_kept(&rig, card);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn t14_a_stop_during_the_check_is_replayed_at_the_next_start() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let up = rig.work(card).join("up");
    verify(&rig, &format!("echo up > {}; sleep 600", up.display()));
    let before = main_sha(&rig);
    let engine = rig.start();
    rig.read(&up).await;
    engine.shutdown().await;

    let run = rig.run(card, 0).await;
    assert_eq!(end(&run), (Some(Outcome::Stopped), Some(EndCause::ServerShutdown)));
    assert_eq!(main_sha(&rig), before);
    assert_kept(&rig, card);
    assert!(!rig.home.join(format!("merge/merge-{card}")).exists());

    verify(&rig, "true");
    let engine = rig.start();
    let run = rig.run(card, 1).await;
    let run = rig.ended(run.id).await;
    engine.shutdown().await;
    assert_eq!(run.cause, Some(EndCause::Merged), "{}", note(&run));
    assert_cleaned(&rig, card);
}

/// A program git would run as a file monitor; it leaves `marker`.
fn marker_script(rig: &Rig) -> (PathBuf, PathBuf) {
    let (script, marker) = (rig.root.join("monitor.sh"), rig.root.join("marker"));
    let body = format!("#!/bin/sh\ntouch '{}'\n", marker.display());
    let mut child = Command::new("sh")
        .arg("-c")
        .arg("cat > \"$1\" && chmod 755 \"$1\"")
        .arg("_")
        .arg(&script)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body.as_bytes()).unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "failed to write monitor script: {status}");
    (script, marker)
}

#[tokio::test(flavor = "multi_thread")]
async fn t15_a_hostile_worktree_runs_nothing_on_the_host() {
    for form in ["a repository for its link", "commondir rewritten"] {
        let Some(rig) = bwrap_rig() else { return };
        let card = validated(&rig, "feature.txt");
        let ws = workspace(&rig, card);
        let (script, marker) = marker_script(&rig);
        let planted = match form {
            "commondir rewritten" => rig.root.join("planted"),
            _ => {
                fs::remove_file(ws.path.join(".git")).unwrap();
                ws.path.clone()
            }
        };
        fs::create_dir_all(&planted).unwrap();
        git(&planted, &["init", "-q"]);
        git(&planted, &["config", "core.fsmonitor", &script.display().to_string()]);
        if form == "commondir rewritten" {
            let common = format!("{}\n", planted.join(".git").display());
            fs::write(ws.admin.join("commondir"), common).unwrap();
        }
        let run = merged_once(&rig, card).await;

        assert!(!marker.exists(), "{form}: the program ran on the host");
        assert_eq!(run.cause, Some(EndCause::Merged), "{form}: {}", note(&run));
        assert_cleaned(&rig, card);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn t16_a_check_that_rewrites_the_merge_s_link_runs_nothing_on_the_host() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let (script, marker) = marker_script(&rig);
    verify(
        &rig,
        &format!("rm .git && git init -q . && git config core.fsmonitor '{}'", script.display()),
    );
    let run = merged_once(&rig, card).await;

    assert_eq!(run.cause, Some(EndCause::Merged), "{}", note(&run));
    assert!(!marker.exists(), "the program ran on the host");
    assert_cleaned(&rig, card);
}

#[tokio::test(flavor = "multi_thread")]
async fn t17_the_returned_card_resumes_its_author_with_the_cause() {
    let Some(rig) = bwrap_rig() else { return };
    verify(&rig, "false");
    let card = rig.card();
    let kitchen = rig.work(card);
    rig.harness.then(
        card,
        format!(
            "started s-author; echo work > f; git add f; git commit -qm f; echo up > {0}/done; \
             while [ ! -e {0}/go ]; do sleep 0.05; done; turn; hold",
            kitchen.display()
        ),
    );
    rig.harness.then(card, "started; hold");
    let engine = rig.start();
    let work = rig.run(card, 0).await;
    rig.read(&kitchen.join("done")).await;
    rig.deliver(&work);
    fs::write(kitchen.join("go"), "").unwrap();
    rig.ended(work.id).await;
    validate(&rig, card);
    let queued = rig.run(card, 1).await;
    let queued = rig.ended(queued.id).await;
    assert_eq!(queued.cause, Some(EndCause::VerifyFailed), "{}", note(&queued));

    let again = rig.run(card, 2).await;
    assert_eq!(again.kind, RunKind::Work);
    let launch = wait("the second launch", || rig.harness.launched(again.id).pop()).await;
    engine.shutdown().await;
    assert_eq!(launch.resume.as_deref(), Some("s-author"));
    let said = EndCause::VerifyFailed.sentence();
    assert!(launch.first_message.contains(said), "{}", launch.first_message);
}

#[tokio::test(flavor = "multi_thread")]
async fn t18_a_machine_with_no_sandbox_merges_nothing() {
    let rig = Rig::with(SandboxMode::Off);
    let card = validated(&rig, "feature.txt");
    let marker = rig.root.join("marker");
    verify(&rig, &format!("touch {}", marker.display()));
    let before = main_sha(&rig);
    let claimed = claim(&rig, card);
    let id = claimed.run.id;
    let none = Backend::Unavailable { detail: "no program".into() };
    merge::run(context(&rig, none), claimed).await;

    let run = rig.store.run(id).unwrap();
    assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::SandboxUnavailable)));
    assert_kept(&rig, card);
    assert!(!marker.exists(), "the check ran unconfined");
    assert_eq!(main_sha(&rig), before);
    assert!(workspace(&rig, card).path.exists());
}

// ---- not numbered ------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn a_card_with_nothing_ahead_thaws_what_waited_for_it() {
    let Some(rig) = bwrap_rig() else { return };
    let card = prepared(&rig);
    let waiting = waiting_for(&rig, card);
    validate(&rig, card);
    let run = merged_once(&rig, card).await;

    assert_eq!(run.cause, Some(EndCause::NothingToMerge), "{}", note(&run));
    assert_eq!(rig.load(waiting).frozen, None);
    assert_eq!(event(&rig, waiting, "card.unfrozen").unwrap()["auto"], true);
    assert_cleaned(&rig, card);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_with_nothing_committed_keeps_its_uncommitted_files() {
    // With its branch, and with a branch somebody removed from under the worktree.
    for branch in [true, false] {
        let Some(rig) = bwrap_rig() else { return };
        let card = prepared(&rig);
        let ws = workspace(&rig, card);
        fs::write(ws.path.join("draft.txt"), "never committed\n").unwrap();
        validate(&rig, card);
        if !branch {
            git(&rig.repo, &["update-ref", "-d", &format!("refs/heads/card/{card}")]);
        }
        let run = merged_once(&rig, card).await;

        assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::DirtyWorktree)), "{branch}");
        assert_returned(&rig, card, EndCause::DirtyWorktree);
        let kept = fs::read_to_string(ws.path.join("draft.txt")).unwrap();
        assert_eq!(kept, "never committed\n");
    }
}

/// An earlier version named the merge's worktree as the author's: one a crash left while the
/// author's was missing holds its admin folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_worktree_left_behind_does_not_keep_the_author_s_place() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    let ws = workspace(&rig, card);
    let repo = repo(&rig);
    let tip = repo.tip(card).unwrap().unwrap();
    repo.discard(&ws.path).unwrap();
    let left = repo.detach(&rig.home.join(format!("merge/card-{card}")), &tip).unwrap();
    assert_eq!(left.admin, ws.admin, "the premise: the name is taken");
    verify(&rig, "false");
    // By hand: a start of the engine would sweep the leftover before the merge met it.
    let claimed = claim(&rig, card);
    let id = claimed.run.id;
    merge::run(context(&rig, detect()), claimed).await;

    let run = rig.store.run(id).unwrap();
    assert_eq!(run.cause, Some(EndCause::VerifyFailed), "{}", note(&run));
    // The returned card's next work run starts with this.
    repo.prepare(&ws).unwrap();
    assert!(!left.path.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_status_that_fails_is_not_a_clean_worktree() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    fs::write(workspace(&rig, card).admin.join("index"), "not an index").unwrap();
    let before = main_sha(&rig);
    let run = merged_once(&rig, card).await;

    assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::Workspace)), "{}", note(&run));
    assert_kept(&rig, card);
    assert_eq!(main_sha(&rig), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_output_keeps_its_end_in_the_card_s_comment() {
    let Some(rig) = bwrap_rig() else { return };
    let card = validated(&rig, "feature.txt");
    verify(
        &rig,
        "for i in $(seq 1 100); do printf '%01000d\\n' $i; done; echo the-last-words; false",
    );
    merged_once(&rig, card).await;

    let said = rig.store.comments(card).unwrap().pop().unwrap().body;
    assert!(said.ends_with("the-last-words\n```"), "{} characters", said.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_reopened_during_the_check_is_not_merged() {
    // Reopened for good, or validated again at a later commit.
    for again in [false, true] {
        let Some(rig) = bwrap_rig() else { return };
        let card = validated(&rig, "feature.txt");
        let work = rig.work(card);
        verify(&rig, &held_check(&work));
        let before = main_sha(&rig);
        let engine = rig.start();
        wait("the check", || work.join("up-0").exists().then_some(())).await;
        rig.store.move_card(&Actor::Human, card, Status::Backlog, None, None, 8).unwrap();
        if again {
            commit(&rig, card, "later.txt", "more\n");
            validate(&rig, card);
        }
        fs::write(work.join("go-0"), "").unwrap();
        let run = first_end(&rig, card).await;

        assert_eq!(end(&run), (Some(Outcome::Stopped), Some(EndCause::Recalled)), "{}", note(&run));
        assert_eq!(main_sha(&rig), before);
        assert!(workspace(&rig, card).path.join("feature.txt").exists());
        engine.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_of_another_project_is_cleaned_in_its_own_repository() {
    let Some(rig) = bwrap_rig() else { return };
    let other = rig.root.join("other");
    fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q", "-b", "main"]);
    git(&other, &["config", "user.name", "Test"]);
    git(&other, &["config", "user.email", "test@wzdr.invalid"]);
    git(&other, &["commit", "-qm", "start", "--allow-empty"]);
    let project = NewProject {
        slug: "other".into(),
        name: "Other".into(),
        repo: other.display().to_string(),
        main_branch: Some("main".into()),
        verify_cmd: None,
    };
    rig.store.create_project(&Actor::Human, &project, 5).unwrap();
    let new = NewCard {
        project: "other".into(),
        title: "t".into(),
        description: "elsewhere".into(),
        status: Some(Status::Done),
        priority: None,
        assignee: None,
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    let backlog = NewCard { status: Some(Status::Backlog), ..new };
    let card = rig.store.create_card(&Actor::Human, &backlog, 5).unwrap().id;
    let elsewhere = Repo::open(&other, "main").unwrap();
    let ws = elsewhere.workspace(card, &rig.home.join("objects"));
    elsewhere.prepare(&ws).unwrap();
    rig.store.move_card(&Actor::Human, card, Status::Done, None, None, 6).unwrap();
    let claimed = claim(&rig, card);
    rig.store.mark_merged(claimed.run.id, card, "", &[], 9).unwrap();
    rig.store.end_run(claimed.run.id, &ending(EndCause::NothingToMerge), 10).unwrap();

    let finished = merge::finish_interrupted(&context(&rig, detect())).unwrap();

    assert_eq!(finished, vec![card], "once, by its own project");
    assert!(!ws.path.exists() && !ws.objects.exists());
    assert_eq!(elsewhere.tip(card).unwrap(), None);
}

/// A card that had a work run, then was archived without being merged.
fn archived(rig: &Rig, file: &str) -> CardId {
    let card = worked(rig, file);
    rig.store.archive_card(&Actor::Human, card, 10).unwrap();
    card
}

/// A card that had a work run, and a commit, and is not archived yet.
fn worked(rig: &Rig, file: &str) -> CardId {
    let card = rig.card_in(Status::Todo, "user");
    let launch = Launch {
        card,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("script".into()),
        entry_seq: rig.load(card).entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    };
    let claimed = rig.store.claim_run(&launch, 8).unwrap();
    let repo = repo(rig);
    repo.ensure_excluded().unwrap();
    repo.prepare(&workspace(rig, card)).unwrap();
    commit(rig, card, file, "work\n");
    rig.store.end_run(claimed.run.id, &ending(EndCause::ByHuman), 9).unwrap();
    card
}

/// What the lead and the user are told of an archived card's worktree: its comment, its events.
fn kept_said(rig: &Rig, card: CardId) -> (Vec<String>, usize) {
    let said = rig.store.comments(card).unwrap();
    let said = said.into_iter().filter(|c| c.author == "system").map(|c| c.body).collect();
    let events = rig.store.events_after(0, usize::MAX).unwrap();
    let kept = events.iter().filter(|e| e.card_id == Some(card) && e.kind == "card.worktree_kept");
    let kept: Vec<_> = kept.collect();
    assert!(kept.iter().all(|e| e.data["archived"] == true), "{kept:?}");
    (said, kept.len())
}

#[tokio::test(flavor = "multi_thread")]
async fn an_archived_card_is_cleaned_only_when_its_worktree_is_clean() {
    let Some(rig) = bwrap_rig() else { return };
    let clean = archived(&rig, "clean.txt");
    let dirty = archived(&rig, "dirty.txt");
    let kept = workspace(&rig, dirty);
    fs::write(kept.path.join("uncommitted"), "mine\n").unwrap();
    let tip = repo(&rig).tip(clean).unwrap().unwrap();
    let gone = archived(&rig, "gone.txt");
    fs::remove_dir_all(workspace(&rig, gone).path).unwrap();

    let finished = merge::finish_interrupted(&context(&rig, detect())).unwrap();

    assert_eq!(finished, vec![clean, gone]);
    assert!(!workspace(&rig, gone).objects.exists());
    let ws = workspace(&rig, clean);
    assert!(!ws.path.exists() && !ws.objects.exists());
    // The branch is the user's to decide on, and the repository holds all of it.
    assert_eq!(repo(&rig).tip(clean).unwrap(), Some(tip));
    assert!(kept.path.join("uncommitted").exists() && kept.objects.exists());
    fsck(&rig);
}

#[tokio::test(flavor = "multi_thread")]
async fn t01_an_archived_card_that_keeps_uncommitted_work_says_so_once() {
    let Some(rig) = bwrap_rig() else { return };
    let card = archived(&rig, "dirty.txt");
    let ws = workspace(&rig, card);
    fs::write(ws.path.join("uncommitted"), "mine\n").unwrap();
    let ctx = context(&rig, detect());

    for _ in 0..2 {
        assert_eq!(merge::finish_interrupted(&ctx).unwrap(), Vec::<CardId>::new());
        assert!(ws.path.join("uncommitted").exists() && ws.objects.exists());
        let (said, kept) = kept_said(&rig, card);
        assert_eq!(kept, 1, "the lead is told once");
        assert_eq!(said.len(), 1, "{said:?}");
        let place = format!(".worktrees/card-{card}");
        assert!(said[0].contains(&place), "{}", said[0]);
        assert!(said[0].contains("uncommitted work, or git could not say"), "{}", said[0]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn t02_an_archived_card_with_a_clean_worktree_is_removed_without_a_word() {
    let Some(rig) = bwrap_rig() else { return };
    let card = archived(&rig, "clean.txt");

    assert_eq!(merge::finish_interrupted(&context(&rig, detect())).unwrap(), vec![card]);

    let ws = workspace(&rig, card);
    assert!(!ws.path.exists() && !ws.objects.exists());
    assert_eq!(kept_said(&rig, card), (Vec::new(), 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn t05_archiving_a_card_while_the_engine_runs_cleans_it_without_a_restart() {
    let Some(rig) = bwrap_rig() else { return };
    let engine = rig.start();
    let (dirty, clean) = (worked(&rig, "dirty.txt"), worked(&rig, "clean.txt"));
    fs::write(workspace(&rig, dirty).path.join("uncommitted"), "mine\n").unwrap();
    rig.store.archive_card(&Actor::Human, dirty, 10).unwrap();
    rig.store.archive_card(&Actor::Human, clean, 11).unwrap();

    wait("the clean card's removal", || (!workspace(&rig, clean).path.exists()).then_some(()))
        .await;
    wait("the dirty card's comment", || (kept_said(&rig, dirty).0.len() == 1).then_some(())).await;
    engine.shutdown().await;

    assert!(workspace(&rig, dirty).path.join("uncommitted").exists());
    assert_eq!(kept_said(&rig, dirty).1, 1);
    assert_eq!(kept_said(&rig, clean), (Vec::new(), 0));
}

/// The look cannot run: no sandbox to run git in.
#[tokio::test(flavor = "multi_thread")]
async fn t06_a_look_that_cannot_run_keeps_the_worktree_and_does_not_claim_work() {
    let rig = Rig::with(SandboxMode::Off);
    let card = archived(&rig, "clean.txt");
    let none = Backend::Unavailable { detail: "no program".into() };
    let ctx = context(&rig, none);

    for _ in 0..2 {
        assert_eq!(merge::finish_interrupted(&ctx).unwrap(), Vec::<CardId>::new());
        assert!(workspace(&rig, card).path.exists());
        let (said, kept) = kept_said(&rig, card);
        assert_eq!((said.len(), kept), (1, 1), "{said:?}");
        assert!(said[0].contains("or git could not say"), "{}", said[0]);
    }
}

// ---- a pull request in place of a local merge (plan of I4, §11) ----------------------------------

const PULL: &str = "https://forge.invalid/owner/repo/pull/1";

/// A bare repository that plays `origin`, and a script in place of the forge's program. What it
/// answers is a file the test writes; what it is asked is kept in `calls` and `args`.
struct Forge {
    dir: PathBuf,
    bare: PathBuf,
}

impl Forge {
    fn new(rig: &Rig) -> Forge {
        let dir = rig.root.join("forge");
        fs::create_dir_all(&dir).unwrap();
        let bare = rig.root.join("forge.git");
        git(&rig.root, &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);
        git(&rig.repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
        git(&rig.repo, &["push", "-q", "origin", "main"]);
        let forge = Forge { dir, bare };
        forge.answer("view", r#"{"state":"OPEN","baseRefName":"main","mergeCommit":null,"mergeable":"MERGEABLE","files":[]}"#);
        forge.answer("create", "open");
        forge.script(
            r#"
if [ "$1" = --version ]; then
  echo "$1" >> "$d/probes"
  echo "gh version 2.45.0 (2024-01-01)"; exit 0
fi
for a in "$@"; do printf '%s\n' "$a"; done >> "$d/args"
echo "$2" >> "$d/calls"
if [ "$2" = create ]; then
  cat > "$d/body"
  case $(cat "$d/create") in
    down) echo 'error connecting to api.github.com' >&2; exit 1 ;;
    *) echo https://forge.invalid/owner/repo/pull/1 ;;
  esac
else
  if [ "$(cat "$d/view")" = sleep ]; then echo $$ > "$d/sleeper"; exec sleep 60; fi
  cat "$d/view"
fi"#,
        );
        forge
    }

    /// Written by a shell, so that no descriptor of this process holds a file that is run.
    fn script(&self, body: &str) {
        let text = format!("#!/bin/sh\nd='{}'\n{body}\n", self.dir.display());
        let mut write = Command::new("sh")
            .args(["-c", "cat > \"$1\" && chmod +x \"$1\"", "sh"])
            .arg(self.dir.join("gh"))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        write.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        assert!(write.wait().unwrap().success());
    }

    /// In one rename: the engine reads while the test writes.
    fn answer(&self, what: &str, text: &str) {
        fs::write(self.dir.join("new"), text).unwrap();
        fs::rename(self.dir.join("new"), self.dir.join(what)).unwrap();
    }

    fn said(&self, what: &str) -> String {
        fs::read_to_string(self.dir.join(what)).unwrap_or_default()
    }

    fn calls(&self, command: &str) -> usize {
        self.said("calls").lines().filter(|line| *line == command).count()
    }

    fn branches(&self) -> Vec<String> {
        let refs =
            git(&self.bare, &["for-each-ref", "--format=%(refname:short)", "refs/heads/card"]);
        refs.lines().map(str::to_owned).collect()
    }

    fn start(&self, rig: &Rig, program: &Path, period_ms: u64) -> Arc<EngineHandle> {
        let mut config: Config = Rig::config();
        config.forge.program = Some(program.display().to_string());
        let config = EngineConfig {
            home: rig.home.clone(),
            config,
            fake_harness: false,
            tick_ms: 100,
            version: "test",
        };
        let harnesses = HarnessSet::standard(false).with(Box::new(rig.harness.clone()));
        let engine = Engine::start_with(rig.store.clone(), config, harnesses).unwrap();
        engine.set_pull_poll_ms(period_ms);
        engine
    }

    fn engine(&self, rig: &Rig) -> Arc<EngineHandle> {
        self.start(rig, &self.dir.join("gh"), 100)
    }

    /// Somebody merges `branch` on the forge; the answer of `view` says so.
    fn merge(&self, rig: &Rig, branch: &str) -> String {
        let clone = rig.root.join("clone");
        git(&rig.root, &["clone", "-q", self.bare.to_str().unwrap(), clone.to_str().unwrap()]);
        git(&clone, &["config", "user.name", "Forge"]);
        git(&clone, &["config", "user.email", "forge@wzdr.invalid"]);
        git(&clone, &["merge", "-q", "--no-ff", "-m", "merge", &format!("origin/{branch}")]);
        git(&clone, &["push", "-q", "origin", "main"]);
        let sha = git(&clone, &["rev-parse", "HEAD"]);
        self.answer("view", &merged_view(&sha, "main"));
        sha
    }
}

fn merged_view(sha: &str, base: &str) -> String {
    format!(
        r#"{{"state":"MERGED","baseRefName":"{base}","mergeCommit":{{"oid":"{sha}"}},"mergeable":"UNKNOWN","files":[{{"path":"card.txt"}}]}}"#
    )
}

fn by_pull_request(rig: &Rig) {
    let patch = ProjectPatch {
        merge_mode: Some(MergeMode::PullRequest),
        name: None,
        main_branch: None,
        verify_cmd: None,
        description: None,
        status: None,
    };
    rig.store.update_project(&Actor::Human, "demo", &patch, 7).unwrap();
}

async fn waits_for_its_pull_request(rig: &Rig, card: CardId) {
    wait("the pull request", || rig.load(card).pull_request).await;
}

fn why_of(engine: &EngineHandle, card: CardId) -> Why {
    plan(&engine.snapshot().unwrap()).why[&card].clone()
}

async fn detail_becomes(engine: &EngineHandle, card: CardId, wanted: Option<&str>) {
    wait("the reason of the card", || match why_of(engine, card) {
        Why::AwaitingPullRequest { detail, .. } => match (detail, wanted) {
            (Some(said), Some(wanted)) => said.contains(wanted).then_some(()),
            (None, None) => Some(()),
            _ => None,
        },
        _ => None,
    })
    .await;
}

async fn not_ready(engine: &EngineHandle, card: CardId, wanted: &str) {
    wait("the card to be held", || match why_of(engine, card) {
        Why::ProjectNotReady { detail } => detail.contains(wanted).then_some(()),
        _ => None,
    })
    .await;
}

#[tokio::test]
async fn t06_a_validated_card_is_pushed_and_proposed_and_the_main_branch_stays() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    let main = main_sha(&rig);

    let engine = forge.engine(&rig);
    let run = first_end(&rig, card).await;
    engine.shutdown().await;

    assert_eq!(end(&run), (Some(Outcome::Succeeded), Some(EndCause::PullRequestOpened)));
    let held = rig.load(card);
    assert_eq!((held.status, held.merged_sha), (Status::Done, None));
    assert_eq!(held.pull_request.as_deref(), Some(PULL));
    assert_eq!(main_sha(&rig), main);
    assert_eq!(git(&forge.bare, &["rev-parse", "main"]), main);
    let tip = repo(&rig).tip(card).unwrap().unwrap();
    let branch = format!("card/{card}-{}", &tip[..8]);
    assert_eq!(forge.branches(), [branch.as_str()]);
    let asked = forge.said("args");
    for word in ["--repo", forge.bare.to_str().unwrap(), "--base", "--head", &branch, "--body-file"]
    {
        assert!(asked.lines().any(|line| line == word), "{word} in {asked}");
    }
    assert!(forge.said("body").contains("what to do"));
    assert!(workspace(&rig, card).path.exists(), "the worktree waits with the card");
    assert_eq!(event(&rig, card, "card.pull_request_opened").unwrap()["url"], PULL);
}

#[tokio::test]
async fn t07_a_merged_pull_request_lands_and_a_closed_one_returns_the_card() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    let engine = forge.engine(&rig);
    waits_for_its_pull_request(&rig, card).await;

    let started = main_sha(&rig);
    let sha = forge.merge(&rig, &forge.branches()[0]);
    wait("the merge to be recorded", || rig.load(card).merged_sha).await;
    assert_eq!(event(&rig, card, "card.merged").unwrap()["base"], serde_json::json!(started));
    wait("the clean-up", || (!workspace(&rig, card).path.exists()).then_some(())).await;
    // The engine still runs beside the test, and the store goes last: the branch gone is not the end.
    wait("the store to go", || (!workspace(&rig, card).objects.exists()).then_some(())).await;
    assert_eq!(rig.load(card).merged_sha.as_deref(), Some(sha.as_str()));
    assert_eq!(main_sha(&rig), sha);
    assert_cleaned(&rig, card);
    fsck(&rig);

    forge.answer("view", r#"{"state":"CLOSED","baseRefName":"main","mergeCommit":null,"mergeable":"UNKNOWN","files":[]}"#);
    let closed = validated(&rig, "other.txt");
    wait("the card to come back", || rig.load(closed).returned_cause).await;
    engine.shutdown().await;
    let held = rig.load(closed);
    assert_eq!(held.returned_cause, Some(EndCause::PullRequestClosed));
    assert_eq!((held.pull_request, held.merged_sha, held.rework_rounds), (None, None, 1));
    assert!(repo(&rig).tip(closed).unwrap().is_some() && workspace(&rig, closed).path.exists());
    assert_eq!(event(&rig, closed, "card.pull_request_closed").unwrap()["url"], PULL);
}

#[tokio::test]
async fn t08_a_card_that_cannot_open_waits_and_is_charged_nothing() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");

    git(&rig.repo, &["remote", "rename", "origin", "elsewhere"]);
    let engine = forge.engine(&rig);
    not_ready(&engine, card, "`origin`").await;
    engine.shutdown().await;
    git(&rig.repo, &["remote", "rename", "elsewhere", "origin"]);

    let engine = forge.start(&rig, &forge.dir.join("no-such-program"), 100);
    not_ready(&engine, card, "no-such-program").await;
    engine.shutdown().await;
    assert!(rig.store.runs(Some(card), false).unwrap().is_empty());
    assert!(forge.branches().is_empty(), "nothing was pushed");

    // A forge that is away: the fetch fails, and it costs the card nothing.
    git(&rig.repo, &["remote", "set-url", "origin", rig.root.join("away.git").to_str().unwrap()]);
    let engine = forge.engine(&rig);
    let run = first_end(&rig, card).await;
    engine.shutdown().await;
    assert_eq!(end(&run), (Some(Outcome::Stopped), Some(EndCause::ForgeUnavailable)));
    assert_kept(&rig, card);
    assert_eq!(rig.load(card).rework_rounds, 0);
    assert_eq!(forge.calls("create"), 0);
    assert!(forge.branches().is_empty());
}

#[tokio::test]
async fn t22_a_forge_that_is_away_is_tried_again_on_the_same_branch() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    // The main branch moved since the card's branch left it: each try rebases anew.
    commit_main(&rig, "user.txt", "mine\n");
    git(&rig.repo, &["push", "-q", "origin", "main"]);
    forge.answer("create", "down");

    // More than a second between two tries: a commit's date is in seconds.
    let engine = forge.start(&rig, &forge.dir.join("gh"), 1_100);
    let third = rig.run(card, 2).await;
    rig.ended(third.id).await;
    let held = rig.load(card);
    assert_eq!((held.status, held.rework_rounds, held.returned_cause), (Status::Done, 0, None));
    for run in
        rig.store.runs(Some(card), false).unwrap().into_iter().filter(|r| r.ended_at.is_some())
    {
        assert_eq!(end(&run), (Some(Outcome::Stopped), Some(EndCause::ForgeUnavailable)));
    }
    assert_eq!(forge.branches().len(), 1, "one branch for all the tries: {:?}", forge.branches());
    // And one period apart: a forge that is away is not asked at every tick.
    let mut starts: Vec<_> =
        rig.store.runs(Some(card), false).unwrap().iter().map(|r| r.started_at).collect();
    starts.sort_unstable();
    assert!(starts.windows(2).all(|two| two[1] - two[0] >= 1_000), "{starts:?}");

    forge.answer("create", "open");
    waits_for_its_pull_request(&rig, card).await;
    engine.shutdown().await;
    assert_eq!(forge.branches().len(), 1, "{:?}", forge.branches());
}

#[tokio::test]
async fn t09_a_local_project_merges_as_before_and_reaches_nothing() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    let before = git(&forge.bare, &["for-each-ref"]);
    git(&rig.repo, &["update-ref", "-d", "refs/remotes/origin/main"]);
    let card = validated(&rig, "card.txt");

    let engine = forge.engine(&rig);
    let run = first_end(&rig, card).await;
    engine.shutdown().await;

    assert_eq!(end(&run), (Some(Outcome::Succeeded), Some(EndCause::Merged)));
    assert_eq!((forge.said("calls"), forge.said("probes")), Default::default());
    assert!(!rig.repo.join(".git/FETCH_HEAD").exists(), "something was fetched");
    assert_eq!(git(&rig.repo, &["for-each-ref", "refs/remotes"]), "");
    assert_eq!(git(&forge.bare, &["for-each-ref"]), before);

    // Beside it, a project that merges by pull request: the two go each their way.
    let (other, proposed) = proposing_project(&rig);
    let beside = validated(&rig, "beside.txt");
    let engine = forge.engine(&rig);
    let merged = first_end(&rig, beside).await;
    waits_for_its_pull_request(&rig, proposed).await;
    engine.shutdown().await;

    assert_eq!(end(&merged), (Some(Outcome::Succeeded), Some(EndCause::Merged)));
    assert_eq!(forge.calls("create"), 1);
    let asked = forge.said("args");
    assert!(asked.lines().any(|line| line == other.to_str().unwrap()), "{asked}");
    assert!(!asked.contains(forge.bare.to_str().unwrap()), "{asked}");
    assert!(!rig.repo.join(".git/FETCH_HEAD").exists(), "something was fetched");
    assert_eq!(git(&rig.repo, &["for-each-ref", "refs/remotes"]), "");
    assert_eq!(git(&forge.bare, &["for-each-ref"]), before);
}

/// A second project, `other`, of mode `pull_request`, with a remote of its own and a validated card.
/// Returns that remote and the card.
fn proposing_project(rig: &Rig) -> (PathBuf, CardId) {
    let folder = rig.root.join("other");
    let bare = rig.root.join("other.git");
    git(&rig.root, &["init", "-q", "-b", "main", folder.to_str().unwrap()]);
    git(&rig.root, &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);
    git(&folder, &["config", "user.name", "Test"]);
    git(&folder, &["config", "user.email", "test@wzdr.invalid"]);
    git(&folder, &["commit", "-qm", "start", "--allow-empty"]);
    git(&folder, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(&folder, &["push", "-q", "origin", "main"]);
    let project = NewProject {
        slug: "other".into(),
        name: "Other".into(),
        repo: folder.display().to_string(),
        main_branch: Some("main".into()),
        verify_cmd: None,
    };
    rig.store.create_project(&Actor::Human, &project, 1).unwrap();
    let patch = ProjectPatch {
        merge_mode: Some(MergeMode::PullRequest),
        name: None,
        main_branch: None,
        verify_cmd: None,
        description: None,
        status: None,
    };
    rig.store.update_project(&Actor::Human, "other", &patch, 2).unwrap();

    let new = NewCard {
        project: "other".into(),
        title: "t".into(),
        description: "what to do".into(),
        status: Some(Status::Backlog),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: Some("user".into()),
        parent_id: None,
        proposal: false,
    };
    let card = rig.store.create_card(&Actor::Human, &new, 4).unwrap().id;
    let repo = Repo::open(&folder, "main").unwrap();
    let ws = repo.workspace(card, &rig.home.join("objects"));
    repo.ensure_excluded().unwrap();
    repo.prepare(&ws).unwrap();
    fs::write(ws.path.join("other.txt"), "work\n").unwrap();
    let env = repo.work_mounts(&ws, "worker").env;
    for args in [&["add", "other.txt"][..], &["commit", "-qm", "other"]] {
        let out = Command::new("git").arg("-C").arg(&ws.path).envs(env.clone()).args(args).output();
        assert!(out.unwrap().status.success(), "{args:?}");
    }
    let tip = repo.tip(card).unwrap();
    rig.store.move_card(&Actor::Human, card, Status::Done, None, tip.as_deref(), 6).unwrap();
    (bare, card)
}

#[tokio::test]
async fn t17_the_program_is_given_the_address_of_origin() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    let upstream = rig.root.join("upstream.git");
    git(&rig.repo, &["remote", "add", "upstream", upstream.to_str().unwrap()]);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    let engine = forge.engine(&rig);
    waits_for_its_pull_request(&rig, card).await;
    engine.shutdown().await;
    let asked = forge.said("args");
    let lines: Vec<&str> = asked.lines().collect();
    let repo_at = lines.iter().position(|line| *line == "--repo").unwrap();
    assert_eq!(lines[repo_at + 1], forge.bare.to_str().unwrap());
}

#[tokio::test]
async fn t18_t19_the_reason_says_what_is_in_the_way() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    let engine = forge.engine(&rig);
    waits_for_its_pull_request(&rig, card).await;

    let open = |mergeable: &str| {
        format!(
            r#"{{"state":"OPEN","baseRefName":"main","mergeCommit":null,"mergeable":"{mergeable}","files":[]}}"#
        )
    };
    forge.answer("view", &open("CONFLICTING"));
    detail_becomes(&engine, card, Some("conflict")).await;
    forge.answer("view", &open("UNKNOWN"));
    detail_becomes(&engine, card, None).await;

    // Merged into another branch: the commit is not on the main branch.
    forge.answer("view", &merged_view("0123456789012345678901234567890123456789", "card/7"));
    detail_becomes(&engine, card, Some("card/7")).await;
    engine.shutdown().await;
    assert_eq!(rig.load(card).merged_sha, None);
    assert!(workspace(&rig, card).path.exists(), "nothing is cleaned");
}

#[tokio::test]
async fn t20_a_file_in_the_way_holds_the_card_until_it_is_put_away() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    let engine = forge.engine(&rig);
    waits_for_its_pull_request(&rig, card).await;

    fs::write(rig.repo.join("card.txt"), "the user's own\n").unwrap();
    let sha = forge.merge(&rig, &forge.branches()[0]);
    detail_becomes(&engine, card, Some("card.txt")).await;
    assert_eq!(rig.load(card).merged_sha, None);

    fs::remove_file(rig.repo.join("card.txt")).unwrap();
    wait("the card to land", || rig.load(card).merged_sha).await;
    engine.shutdown().await;
    assert_eq!(main_sha(&rig), sha);
}

#[tokio::test]
async fn t21_a_program_that_does_not_answer_is_stopped_and_ends_the_round() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let cards = [validated(&rig, "one.txt"), validated(&rig, "two.txt")];
    let engine = forge.engine(&rig);
    for card in cards {
        waits_for_its_pull_request(&rig, card).await;
    }
    engine.shutdown().await;

    // A round of the stopped engine may still be under way.
    tokio::time::sleep(Duration::from_millis(600)).await;
    forge.answer("view", "sleep");
    let before = forge.calls("view");
    // One round, at the start; the next one is a minute away.
    let engine = forge.start(&rig, &forge.dir.join("gh"), 60_000);
    wait("the first read", || (forge.calls("view") > before).then_some(())).await;
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert_eq!(forge.calls("view"), before + 1, "the round goes on past a silent forge");
    let sleeper = forge.said("sleeper");
    assert!(!Path::new("/proc").join(sleeper.trim()).exists(), "the program {sleeper} still runs");
    for card in cards {
        assert_eq!(rig.load(card).status, Status::Done);
        assert_eq!(rig.load(card).pull_request.as_deref(), Some(PULL));
    }
    engine.shutdown().await;
}

#[tokio::test]
async fn t23_a_rebase_that_leaves_nothing_proposes_nothing() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    // The same content reached the main branch another way.
    commit_main(&rig, "card.txt", "work\n");
    git(&rig.repo, &["push", "-q", "origin", "main"]);

    let engine = forge.engine(&rig);
    let run = first_end(&rig, card).await;
    engine.shutdown().await;
    assert_eq!(end(&run), (Some(Outcome::Succeeded), Some(EndCause::NothingToMerge)));
    assert_eq!(rig.load(card).merged_sha.as_deref(), Some(""));
    assert_eq!(forge.said("calls"), "");
    assert!(forge.branches().is_empty());
}

#[tokio::test]
async fn t24_a_card_reopened_while_it_waits_is_asked_about_no_more() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    let engine = forge.engine(&rig);
    waits_for_its_pull_request(&rig, card).await;

    rig.store.move_card(&Actor::Human, card, Status::Backlog, None, None, 9).unwrap();
    assert_eq!(rig.load(card).pull_request, None);
    let said = rig.store.comments(card).unwrap();
    assert!(said.iter().any(|c| c.body.contains("still open") && c.body.contains(PULL)));
    // A round under way may still hold the card.
    tokio::time::sleep(Duration::from_millis(600)).await;
    let asked = forge.calls("view");
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(forge.calls("view"), asked);
    engine.shutdown().await;
}

#[tokio::test]
async fn t25_the_longest_description_is_sent_whole() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let description = "€".repeat(MAX_DESCRIPTION);
    let new = NewCard {
        project: "demo".into(),
        title: "t".into(),
        description: description.clone(),
        status: Some(Status::Backlog),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: Some("user".into()),
        parent_id: None,
        proposal: false,
    };
    let card = rig.store.create_card(&Actor::Human, &new, 4).unwrap().id;
    let repo = repo(&rig);
    repo.ensure_excluded().unwrap();
    repo.prepare(&workspace(&rig, card)).unwrap();
    commit(&rig, card, "card.txt", "work\n");
    validate(&rig, card);

    let engine = forge.engine(&rig);
    waits_for_its_pull_request(&rig, card).await;
    engine.shutdown().await;
    assert!(forge.said("body").starts_with(&description), "{} bytes", forge.said("body").len());
}

#[tokio::test]
async fn a_main_branch_ahead_of_origin_holds_the_card() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    commit_main(&rig, "user.txt", "not pushed\n");

    // Known from the last fetch or push: no run is started.
    let engine = forge.engine(&rig);
    not_ready(&engine, card, "1 commit(s) that `origin` lacks").await;
    engine.shutdown().await;
    assert!(rig.store.runs(Some(card), false).unwrap().is_empty());

    // Never fetched: the run finds it, and charges nothing.
    git(&rig.repo, &["update-ref", "-d", "refs/remotes/origin/main"]);
    let engine = forge.engine(&rig);
    let run = first_end(&rig, card).await;
    engine.shutdown().await;
    assert_eq!(end(&run), (Some(Outcome::Stopped), Some(EndCause::ForgeUnavailable)));
    assert!(note(&run).contains("lacks"), "{}", note(&run));
    assert_kept(&rig, card);
    assert!(forge.branches().is_empty());
}

#[tokio::test]
async fn a_push_the_forge_refuses_is_not_tried_as_if_it_were_away() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    let hook = forge.bare.join("hooks/pre-receive");
    let mut write = Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod +x \"$1\"", "sh"])
        .arg(&hook)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    write.stdin.take().unwrap().write_all(b"#!/bin/sh\nexit 1\n").unwrap();
    assert!(write.wait().unwrap().success());
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");

    let engine = forge.engine(&rig);
    let run = first_end(&rig, card).await;
    engine.shutdown().await;
    assert_eq!(end(&run), (Some(Outcome::Failed), Some(EndCause::Workspace)));
    assert!(note(&run).contains("rejected"), "{}", note(&run));
    assert_eq!(forge.calls("create"), 0);
}

#[tokio::test]
async fn a_forge_silent_three_reads_is_said_on_the_card() {
    let Some(rig) = bwrap_rig() else { return };
    let forge = Forge::new(&rig);
    by_pull_request(&rig);
    let card = validated(&rig, "card.txt");
    let engine = forge.engine(&rig);
    waits_for_its_pull_request(&rig, card).await;
    forge.answer("view", "not json");
    detail_becomes(&engine, card, Some("does not answer")).await;
    engine.shutdown().await;
}

#[test]
fn a_card_reopened_while_its_pull_request_opens_is_not_given_it() {
    let rig = Rig::with(SandboxMode::Off);
    let card = validated(&rig, "card.txt");
    let run = claim(&rig, card).run.id;
    rig.store.move_card(&Actor::Human, card, Status::Backlog, None, None, 9).unwrap();
    rig.store.set_pull_request(run, card, PULL, 10).unwrap();
    assert_eq!(rig.load(card).pull_request, None);
    let said = rig.store.comments(card).unwrap();
    assert!(said.iter().any(|c| c.body.contains("still be merged") && c.body.contains(PULL)));
}

#[test]
fn a_project_switches_back_until_a_card_waits_for_its_pull_request() {
    let rig = Rig::with(SandboxMode::Off);
    let card = validated(&rig, "card.txt");
    let switch = |to| {
        let patch = ProjectPatch {
            merge_mode: Some(to),
            name: None,
            main_branch: None,
            verify_cmd: None,
            description: None,
            status: None,
        };
        rig.store.update_project(&Actor::Human, "demo", &patch, 7)
    };
    // Done and not merged, with no pull request: the user may change their mind.
    switch(MergeMode::PullRequest).unwrap();
    switch(MergeMode::Local).unwrap();
    switch(MergeMode::PullRequest).unwrap();
    let run = claim(&rig, card).run.id;
    rig.store.set_pull_request(run, card, PULL, 10).unwrap();
    let refused = switch(MergeMode::Local).unwrap_err().to_string();
    assert!(refused.contains("waiting for a pull request"), "{refused}");
}
