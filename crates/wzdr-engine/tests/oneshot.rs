#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A harness that is told through a file and leaves after each turn (plan §10.1, §10.2): the resume
//! that carries the nudge, the input that is closed, the state kept for a card.

mod support;

use std::fs;
use std::process::Command;

use support::{Rig, git, sandbox, wait};
use wzdr_core::model::{Actor, CardId, EndCause, Outcome, Status};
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

/// A card nothing launches on, with its branch, store and worktree.
fn prepared(rig: &Rig, file: &str) -> CardId {
    let card = rig.card_in(Status::Backlog, "user");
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
    let tip = repo.tip(card).unwrap();
    rig.store.move_card(&Actor::Human, card, Status::Done, None, tip.as_deref(), 6).unwrap();
    card
}

#[tokio::test(flavor = "multi_thread")]
async fn t12_the_state_an_adapter_keeps_for_a_card_goes_with_the_card() {
    if !sandbox() {
        return;
    }
    let rig = Rig::new();
    rig.use_inbox();
    let (inside, outside) = (prepared(&rig, "one.txt"), prepared(&rig, "two.txt"));
    let kept = rig.home.join(format!("harness/{}/cards/card-{inside}", support::INBOX_ID));
    let elsewhere = rig.root.join("not-the-harness-folder");
    for dir in [&kept, &elsewhere] {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("state"), "a session").unwrap();
    }
    {
        let mut states = rig.inbox.card_states.lock().unwrap();
        states.insert(inside, kept.clone());
        states.insert(outside, elsewhere.clone());
    }
    // Before the merge the card is validated, its state in place.
    assert!(kept.join("state").is_file());

    let engine = rig.start();
    for card in [inside, outside] {
        let run = rig.run(card, 0).await;
        rig.ended(run.id).await;
        wait("the clean-up", || {
            rig.load(card)
                .merged_sha
                .is_some()
                .then_some(())
                .filter(|()| !rig.repo.join(format!(".worktrees/card-{card}")).exists())
        })
        .await;
    }
    engine.shutdown().await;
    assert!(!kept.exists(), "the folder of a merged card stays");
    assert!(elsewhere.join("state").is_file(), "a path outside the harness folder was removed");
    git(&rig.repo, &["rev-parse", "main"]);
}
