#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A harness that is told through a file and leaves after each turn (plan §10.1, §10.2): the resume
//! that carries the nudge, the input that is closed, the state kept for a card.

mod support;

use std::fs;
use std::process::Command;

use support::{Rig, git, sandbox, wait};
use wzdr_core::model::{Actor, CardId, EndCause, NewFreeze, Outcome, Status};
use wzdr_git::Repo;

#[tokio::test(flavor = "multi_thread")]
async fn t7_a_turn_with_nothing_delivered_resumes_the_session_once_with_the_nudge() {
    // Handing over in the second process: delivered.
    let rig = Rig::new();
    rig.use_inbox();
    let card = rig.card();
    let gate = rig.work(card).join("gate");
    rig.scripts().then(card, "started s-1; turn");
    rig.scripts().then(
        card,
        format!("started s-1; while [ ! -f {0} ]; do sleep 0.05; done; turn", gate.display()),
    );
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    let launches = wait("the second process", || {
        Some(rig.scripts().launched(run.id)).filter(|launches| launches.len() == 2)
    })
    .await;
    assert_eq!(launches[0].resume, None);
    assert_eq!(launches[1].resume.as_deref(), Some("s-1"));
    assert!(
        launches[1].first_message.contains("You ended your turn without handing over"),
        "{}",
        launches[1].first_message
    );
    rig.deliver(&run);
    fs::write(&gate, "open").unwrap();
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Succeeded), Some(EndCause::Delivered)));
    assert_eq!(rig.scripts().launched(run.id).len(), 2, "resumed once");
    engine.shutdown().await;

    // Not handing over then: given up, and not resumed again.
    let rig = Rig::new();
    rig.use_inbox();
    let card = rig.card();
    rig.scripts().then(card, "started s-1; turn");
    rig.scripts().then(card, "started s-1; turn");
    rig.scripts().then(card, "started s-1; turn");
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Failed), Some(EndCause::NoDelivery)));
    assert_eq!(rig.scripts().launched(run.id).len(), 2);
    let nudged = rig.kinds(card).into_iter().filter(|kind| kind == "run.nudged").count();
    assert_eq!(nudged, 1);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t03_a_card_frozen_under_a_session_told_through_a_file_ends_frozen() {
    let rig = Rig::new();
    rig.use_inbox();
    let card = rig.card();
    let work = rig.work(card);
    rig.scripts().then(
        card,
        format!("started s-1; echo up > {0}/up; inbox_wait > {0}/told; turn", work.display()),
    );
    // What a resume for a nudge would run.
    rig.scripts().then(card, "started s-1; turn");
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    rig.read(&work.join("up")).await;
    let freeze =
        NewFreeze { reason: "wait for me".into(), until_cards: Vec::new(), until_request: None };
    rig.store.freeze_card(&Actor::Lead, card, &freeze, 6).unwrap();
    assert!(rig.read(&work.join("told")).await.contains("frozen by lead: wait for me"));
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Stopped), Some(EndCause::Frozen)));
    assert_eq!(rig.scripts().launched(run.id).len(), 1, "resumed for a nudge");
    assert!(!rig.kinds(card).contains(&"run.nudged".to_owned()));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t11_a_process_told_through_a_file_finds_its_input_closed() {
    let rig = Rig::new();
    rig.use_inbox();
    let card = rig.card();
    let work = rig.work(card);
    // `cat` returns at the end of its input: with a pipe left open it would wait for the run's limit.
    rig.scripts().then(
        card,
        format!("started; echo up > {0}/up; cat | wc -c > {0}/bytes; turn", work.display()),
    );
    let engine = rig.start();
    rig.run(card, 0).await;
    assert_eq!(rig.read(&work.join("bytes")).await.trim(), "0");
    engine.shutdown().await;
}

/// A card in `status`, with its branch, store and worktree and one commit.
fn prepared(rig: &Rig, file: &str, status: Status) -> CardId {
    let card = rig.card_in(status, "user");
    let repo = Repo::open(&rig.repo, "main").unwrap();
    repo.ensure_excluded().unwrap();
    let ws = repo.workspace(card, &rig.home.join("objects"));
    repo.prepare(&ws).unwrap();
    fs::write(ws.path.join(file), "work\n").unwrap();
    let env = repo.work_mounts(&ws, "worker").env;
    for args in [&["add", "-f", file][..], &["commit", "-qm", file]] {
        let out = Command::new("git").arg("-C").arg(&ws.path).envs(env.clone()).args(args).output();
        assert!(out.unwrap().status.success());
    }
    card
}

fn validate(rig: &Rig, card: CardId) {
    let tip = Repo::open(&rig.repo, "main").unwrap().tip(card).unwrap();
    rig.store.move_card(&Actor::Human, card, Status::Done, None, tip.as_deref(), 6).unwrap();
}

/// A folder that holds `state`, which the test reads to know whether it was removed.
fn kept(dir: &std::path::Path) -> std::path::PathBuf {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("state"), "a session").unwrap();
    dir.to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn t12_the_state_an_adapter_keeps_for_a_card_goes_with_the_card() {
    if !sandbox() {
        return;
    }
    let rig = Rig::new();
    rig.use_inbox();
    let harness = rig.home.join("harness");
    // The card in review, and three that name a path the engine must refuse.
    let inside = prepared(&rig, "one.txt", Status::Review);
    let (elsewhere, base, parent) = (
        prepared(&rig, "two.txt", Status::Backlog),
        prepared(&rig, "three.txt", Status::Backlog),
        prepared(&rig, "four.txt", Status::Backlog),
    );
    let states = [
        (inside, kept(&harness.join(format!("{}/cards/card-{inside}", support::INBOX_ID)))),
        (elsewhere, kept(&rig.root.join("not-the-harness-folder"))),
        // The harness folder itself holds every adapter's state: never removed whole.
        (base, harness.clone()),
        (parent, kept(&harness.join("../left-by-a-dot-dot-path"))),
    ];
    for (card, path) in &states {
        rig.inbox.card_states.lock().unwrap().insert(*card, path.clone());
    }

    // While the card is in review the state is there, whatever the clean-up of a start does.
    let engine = rig.start();
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    assert!(states[0].1.join("state").is_file(), "removed while the card is in review");

    // Merged: the folder goes with the card, and nothing that was refused.
    for (card, _) in &states {
        validate(&rig, *card);
        let run = rig.run(*card, 0).await;
        rig.ended(run.id).await;
        wait("the clean-up", || {
            let gone = !rig.repo.join(format!(".worktrees/card-{card}")).exists();
            (rig.load(*card).merged_sha.is_some() && gone).then_some(())
        })
        .await;
    }
    engine.shutdown().await;
    assert!(!states[0].1.exists(), "the folder of a merged card stays");
    assert!(states[1].1.join("state").is_file(), "a path outside the harness folder was removed");
    assert!(harness.join("../left-by-a-dot-dot-path/state").is_file(), "a path with `..` went");
    assert!(harness.is_dir(), "the harness folder itself was removed");
    git(&rig.repo, &["rev-parse", "main"]);
}
