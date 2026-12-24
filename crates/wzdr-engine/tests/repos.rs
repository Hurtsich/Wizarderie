#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A project of two repositories: a card works, is merged and is cleaned up in its own (plan I3
//! §7.3). Every test but the one that needs no sandbox needs bubblewrap, as the suites it follows.

mod support;

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use support::{Rig, git, sandbox, wait};
use wzdr_core::dispatch::plan;
use wzdr_core::model::{
    Actor, CardId, EndCause, Outcome, ProjectPatch, RepositoryPatch, Run, RunKind, Status, Usage,
};
use wzdr_core::ports::EnginePort;
use wzdr_core::snapshot::{Launch, Why};
use wzdr_engine::{Ctx, merge};
use wzdr_git::Repo;
use wzdr_harness::{HarnessSet, HostEnv};
use wzdr_sandbox::detect;
use wzdr_store::{Claimed, RunEnding};

fn repo_at(path: &Path) -> Repo {
    Repo::open(path, "main").unwrap()
}

/// A card nothing launches on, with its branch, store and worktree in the repository at `path`.
fn prepared(rig: &Rig, name: &str, path: &Path) -> CardId {
    let card = rig.card_on(name, Status::Backlog, "user");
    let repo = repo_at(path);
    repo.ensure_excluded().unwrap();
    repo.prepare(&repo.workspace(card, &rig.home.join("objects"))).unwrap();
    card
}

/// A commit in the card's worktree, made the way its agent makes it.
fn commit(rig: &Rig, path: &Path, card: CardId, file: &str) {
    let repo = repo_at(path);
    let ws = repo.workspace(card, &rig.home.join("objects"));
    fs::write(ws.path.join(file), "work\n").unwrap();
    let env = repo.work_mounts(&ws, "worker").env;
    for args in [&["add", "-f", file][..], &["commit", "-qm", file]] {
        let out = Command::new("git")
            .arg("-C")
            .arg(&ws.path)
            .envs(env.clone())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
}

fn validate(rig: &Rig, path: &Path, card: CardId) {
    let tip = repo_at(path).tip(card).unwrap();
    rig.store.move_card(&Actor::Human, card, Status::Done, None, tip.as_deref(), 6).unwrap();
}

/// A validated card of the repository at `path` with one commit that adds `file`.
fn validated(rig: &Rig, name: &str, path: &Path, file: &str) -> CardId {
    let card = prepared(rig, name, path);
    commit(rig, path, card, file);
    validate(rig, path, card);
    card
}

fn verify_first(rig: &Rig, command: &str) {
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

fn verify_second(rig: &Rig, name: &str, command: &str) {
    let patch = RepositoryPatch { main_branch: None, verify_cmd: Some(command.to_owned()) };
    rig.store.update_repo(&Actor::Human, "demo", name, &patch, 7).unwrap();
}

async fn first_end(rig: &Rig, card: CardId) -> Run {
    let run = rig.run(card, 0).await;
    rig.ended(run.id).await
}

fn context(rig: &Rig) -> Arc<Ctx> {
    let host = HostEnv {
        home: rig.home.clone(),
        self_exe: std::env::current_exe().unwrap(),
        path: Vec::new(),
        program_override: None,
        auth_mode: None,
    };
    let (harnesses, home) = (HarnessSet::standard(false), rig.home.clone());
    Arc::new(Ctx::new(rig.store.clone(), harnesses, home, Rig::config(), detect(), host))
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

fn gone(rig: &Rig, path: &Path, card: CardId) {
    let ws = repo_at(path).workspace(card, &rig.home.join("objects"));
    assert!(!ws.path.exists(), "the worktree of card {card} stays");
    assert!(!ws.objects.exists(), "the store of card {card} stays");
    assert_eq!(repo_at(path).tip(card).unwrap(), None, "the branch of card {card} stays");
}

#[tokio::test(flavor = "multi_thread")]
async fn t11_a_card_works_in_its_own_repository_and_sees_no_other() {
    if !sandbox() {
        return;
    }
    let rig = Rig::new();
    let second = rig.second("web");
    fs::write(second.join(".env"), "KEY=second\n").unwrap();
    let card = rig.card_on("web", Status::Todo, "qc");
    let work = rig.work(card);
    let (w, first, other) = (work.display(), rig.repo.display(), second.display());
    rig.harness.then(
        card,
        format!(
            r#"started
{{
  pwd
  ls {first} >/dev/null 2>&1 && echo first-visible || echo first-absent
  echo "env=[$(cat {other}/.env)]"
  (echo x >> {other}/README.md) 2>/dev/null || echo readme-read-only
  echo end
}} > {w}/seen
read go; turn; hold"#
        ),
    );
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    let seen = wait("what the worker saw", || {
        fs::read_to_string(work.join("seen")).ok().filter(|t| t.ends_with("end\n"))
    })
    .await;
    let tree = second.join(format!(".worktrees/card-{card}"));
    assert_eq!(seen, format!("{}\nfirst-absent\nenv=[]\nreadme-read-only\nend\n", tree.display()));
    // The branch and the worktree are the second's; the first has neither.
    assert!(repo_at(&second).tip(card).unwrap().is_some());
    assert_eq!(repo_at(&rig.repo).tip(card).unwrap(), None);
    assert!(!rig.worktree(card).exists());
    assert!(!git(&rig.repo, &["branch", "--list", "card/*"]).contains("card/"));
    let _ = run;
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t12_a_merge_runs_the_check_of_its_repository_and_moves_its_branch() {
    if !sandbox() {
        return;
    }
    let rig = Rig::new();
    let second = rig.second("web");
    // The first's check would fail; the second's passes only when the card's file is there.
    verify_first(&rig, "exit 1");
    verify_second(&rig, "web", "test -f feature.txt");
    let card = validated(&rig, "web", &second, "feature.txt");
    let first_before = git(&rig.repo, &["rev-parse", "main"]);
    let second_before = git(&second, &["rev-parse", "main"]);

    let engine = rig.start();
    let run = first_end(&rig, card).await;
    engine.shutdown().await;

    let note = run.note.clone().unwrap_or_default();
    assert_eq!(
        (run.outcome, run.cause),
        (Some(Outcome::Succeeded), Some(EndCause::Merged)),
        "{note}"
    );
    assert_eq!(git(&second, &["show", "main:feature.txt"]), "work");
    let merged = rig.load(card).merged_sha.unwrap();
    assert_eq!(merged, git(&second, &["rev-parse", "main"]));
    assert_ne!(merged, second_before);
    assert_eq!(git(&rig.repo, &["rev-parse", "main"]), first_before, "the first stays");
    gone(&rig, &second, card);
}

#[tokio::test(flavor = "multi_thread")]
async fn t13_two_repositories_of_a_project_merge_one_at_a_time() {
    if !sandbox() {
        return;
    }
    let rig = Rig::new();
    let second = rig.second("web");
    // Each check waits for a file in its own repository, which the sandbox shows.
    let (release_first, release_second) = (rig.repo.join("release"), second.join("release"));
    let waits = |file: &Path| format!("while [ ! -e {} ]; do sleep 0.05; done", file.display());
    verify_first(&rig, &waits(&release_first));
    verify_second(&rig, "web", &waits(&release_second));
    let one = validated(&rig, "web", &second, "web.txt");
    // A card of the project's own repository: made on it by `""`.
    let new = wzdr_core::model::NewCard {
        project: "demo".into(),
        title: "t".into(),
        description: String::new(),
        status: Some(Status::Backlog),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: Some("user".into()),
        parent_id: None,
        proposal: false,
    };
    let own = rig.store.create_card_on(&Actor::Human, &new, Some(""), 4).unwrap().id;
    let repo = repo_at(&rig.repo);
    repo.ensure_excluded().unwrap();
    repo.prepare(&repo.workspace(own, &rig.home.join("objects"))).unwrap();
    commit(&rig, &rig.repo, own, "own.txt");
    validate(&rig, &rig.repo, own);

    let engine = rig.start();
    // Whichever starts, the other waits behind it.
    let (first, second_card) = wait("one merge to start", || {
        let started = |card| !rig.store.runs(Some(card), false).unwrap().is_empty();
        match (started(one), started(own)) {
            (true, false) => Some((one, own)),
            (false, true) => Some((own, one)),
            _ => None,
        }
    })
    .await;
    let why = plan(&engine.snapshot().unwrap()).why;
    assert_eq!(why[&second_card], Why::MergeQueued { behind: first });
    assert!(rig.store.runs(Some(second_card), false).unwrap().is_empty());
    fs::write(&release_first, "").unwrap();
    fs::write(&release_second, "").unwrap();
    let (a, b) = (first_end(&rig, one).await, first_end(&rig, own).await);
    engine.shutdown().await;

    assert_eq!((a.cause, b.cause), (Some(EndCause::Merged), Some(EndCause::Merged)));
    assert_eq!(git(&second, &["show", "main:web.txt"]), "work");
    assert_eq!(git(&rig.repo, &["show", "main:own.txt"]), "work");
    assert!(
        git(&rig.repo, &["ls-tree", "-r", "--name-only", "main"]).lines().all(|f| f != "web.txt")
    );
    assert_eq!(rig.load(one).merged_sha.unwrap(), git(&second, &["rev-parse", "main"]));
    assert_eq!(rig.load(own).merged_sha.unwrap(), git(&rig.repo, &["rev-parse", "main"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn t14_a_repository_that_is_gone_holds_its_cards_and_no_other() {
    let rig = Rig::with(wzdr_core::model::SandboxMode::Off);
    let second = rig.second("web");
    let card = rig.card_on("web", Status::Todo, "user");
    let own = rig.card();
    rig.harness.then(own, "started\nhold");
    let moved = rig.root.join("moved");
    fs::rename(&second, &moved).unwrap();

    let engine = rig.start();
    let why = wait("the reason", || {
        let snapshot = engine.snapshot().unwrap();
        snapshot.cards.iter().find(|f| f.card.id == card)?.project_problem.clone()
    })
    .await;
    assert!(why.contains(&second.display().to_string()), "{why}");
    assert!(why.contains("not the root of a git repository"), "{why}");
    // The card of the project's own repository starts; the other does not.
    rig.run(own, 0).await;
    assert!(rig.store.runs(Some(card), false).unwrap().is_empty());
    let snapshot = engine.snapshot().unwrap();
    assert_eq!(snapshot.cards.iter().find(|f| f.card.id == own).unwrap().project_problem, None);
    engine.shutdown().await;
}

/// A card merged and not yet cleaned, in the repository at `path`.
fn merged_card(rig: &Rig, name: &str, path: &Path) -> CardId {
    let card = prepared(rig, name, path);
    rig.store.move_card(&Actor::Human, card, Status::Done, None, None, 6).unwrap();
    let claimed = claim(rig, card);
    rig.store.mark_merged(claimed.run.id, card, "", &[], 9).unwrap();
    rig.store.end_run(claimed.run.id, &ending(EndCause::NothingToMerge), 10).unwrap();
    card
}

#[tokio::test(flavor = "multi_thread")]
async fn t15_the_clean_up_visits_each_repository_for_its_own_cards() {
    if !sandbox() {
        return;
    }
    let rig = Rig::new();
    let second = rig.second("web");
    let in_first = merged_card(&rig, "", &rig.repo);
    let in_second = merged_card(&rig, "web", &second);
    // Work in progress in each repository, which no clean-up may touch.
    let live_first = prepared(&rig, "", &rig.repo);
    let live_second = prepared(&rig, "web", &second);
    let before = (git(&rig.repo, &["branch", "--list"]), git(&second, &["branch", "--list"]));

    let mut finished = merge::finish_interrupted(&context(&rig)).unwrap();
    finished.sort_unstable();

    assert_eq!(finished, vec![in_first, in_second], "each card once, by its own repository");
    gone(&rig, &rig.repo, in_first);
    gone(&rig, &second, in_second);
    for (path, live) in [(&rig.repo, live_first), (&second, live_second)] {
        assert!(repo_at(path).tip(live).unwrap().is_some(), "the branch of card {live} stays");
        let ws = repo_at(path).workspace(live, &rig.home.join("objects"));
        assert!(ws.path.exists() && ws.objects.exists(), "the work of card {live} stays");
    }
    let after = (git(&rig.repo, &["branch", "--list"]), git(&second, &["branch", "--list"]));
    assert_eq!(
        before.0.contains(&format!("card/{live_first}")),
        after.0.contains(&format!("card/{live_first}"))
    );
    assert_eq!(
        before.1.contains(&format!("card/{live_second}")),
        after.1.contains(&format!("card/{live_second}"))
    );
    // The other repository's card is not the business of the first's visit.
    assert!(!repo_at(&rig.repo).workspace(in_second, &rig.home.join("objects")).path.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn t15_a_review_tree_of_the_second_repository_is_discarded_at_a_recovery() {
    let rig = Rig::with(wzdr_core::model::SandboxMode::Off);
    let second = rig.second("web");
    let card = rig.card_on("web", Status::Review, "qc");
    let launch = Launch {
        card,
        kind: RunKind::Review,
        role: Some("qc".into()),
        instance: Some(1),
        harness: Some("script".into()),
        entry_seq: rig.load(card).entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: false,
        trial: false,
    };
    let claimed = rig.store.claim_run(&launch, 8).unwrap();
    let tree = rig.home.join(format!("review/review-{card}"));
    let sha = git(&second, &["rev-parse", "HEAD"]);
    repo_at(&second).detach(&tree, &sha).unwrap();
    rig.store.end_run(claimed.run.id, &ending(EndCause::Delivered), 9).unwrap();
    assert!(tree.exists());

    // The next start discards it, from the repository it was made in.
    let engine = rig.start();
    wait("the review's tree to go", || (!tree.exists()).then_some(())).await;
    engine.shutdown().await;
    assert!(!git(&second, &["worktree", "list"]).contains("review"));
}
