#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The ends that are not a delivery: a harness that fails, a time limit, a stop, a card taken away,
//! and what every end leaves behind (GC8).

mod support;

use std::path::Path;
use std::time::Duration;

use support::{Rig, send, wait};
use wzdr_core::dispatch::plan;
use wzdr_core::lead::{digest, notices};
use wzdr_core::model::{
    Actor, EndCause, NewFreeze, NewRequest, Outcome, RequestForm, RequestKind, Run, RunKind,
    Settings, Status,
};
use wzdr_core::ports::EnginePort;
use wzdr_core::snapshot::Why;

/// One run of a fresh board whose script is `script`.
async fn failed(script: &str) -> Run {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, script);
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    let run = rig.ended(run.id).await;
    engine.shutdown().await;
    run
}

#[tokio::test(flavor = "multi_thread")]
async fn t4_a_harness_that_fails_is_named_by_its_cause() {
    let auth = failed(
        r#"started; say '{"event":"error","kind":"auth","detail":"not logged in"}'
say '{"event":"turn_ended","ok":false}'; exit 1"#,
    )
    .await;
    assert_eq!((auth.outcome, auth.cause), (Some(Outcome::Failed), Some(EndCause::HarnessAuth)));
    assert_eq!(auth.note.as_deref(), Some("not logged in"));

    let limit = failed(
        r#"started; say '{"event":"error","kind":"limit","detail":"spent","reset_at":9999999999999}'
exit 1"#,
    )
    .await;
    assert_eq!(limit.cause, Some(EndCause::HarnessLimit));
    assert_eq!(limit.reset_at, Some(9_999_999_999_999));

    let crash = failed("started; exit 7").await;
    assert_eq!(crash.cause, Some(EndCause::HarnessError));
    assert_eq!(crash.note.as_deref(), Some("process exited with code 7"));
}

#[tokio::test(flavor = "multi_thread")]
async fn t5_the_time_limit_ends_the_process_and_its_child() {
    let rig = Rig::new();
    rig.setting("run.max_secs", "1");
    let card = rig.card();
    let beat = rig.work(card).join("beat");
    rig.harness.then(
        card,
        format!(
            "started; (while :; do echo . >> {}; sleep 0.05; done) & sleep 600",
            beat.display()
        ),
    );
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Failed), Some(EndCause::Timeout)));
    assert_still(&beat).await;
    engine.shutdown().await;
}

/// Nothing writes the file any more.
async fn assert_still(file: &Path) {
    let size = || std::fs::metadata(file).unwrap().len();
    let before = size();
    assert!(before > 0);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(size(), before, "a process of the run still writes");
}

#[tokio::test(flavor = "multi_thread")]
async fn t6_a_run_stopped_by_hand_or_recalled() {
    let rig = Rig::new();
    let card = rig.card();
    let up = rig.work(card).join("up");
    rig.harness.then(card, format!("started; echo up > {}; sleep 600", up.display()));
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    rig.read(&up).await;
    engine.stop_run(run.id).unwrap();
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Stopped), Some(EndCause::ByHuman)));
    assert_eq!(rig.load(card).status, Status::InProgress);

    engine.set_recall_grace_ms(400);
    let card = rig.card_in(Status::Review, "qc");
    let work = rig.work(card);
    rig.harness.then(
        card,
        format!(
            "started; echo up > {0}/up; read -r told; printf '%s\\n' \"$told\" > {0}/told; hold",
            work.display()
        ),
    );
    let run = rig.run(card, 0).await;
    assert_eq!(run.kind, RunKind::Review);
    rig.read(&work.join("up")).await;
    rig.store.move_card(&Actor::Human, card, Status::Backlog, None, None, 6).unwrap();
    assert!(rig.read(&work.join("told")).await.contains("left the state"));
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Stopped), Some(EndCause::Recalled)));
    engine.shutdown().await;
}

/// Not one of the numbered: Hermes prints the session's id on standard error from the start, before
/// any line of standard output; the engine reads that output too, so a first turn that is cut leaves
/// the board the id, and the card's next run resumes the session instead of starting a new one.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_turn_cut_still_leaves_the_run_its_session() {
    let rig = Rig::new();
    let card = rig.card();
    // As Hermes: the id on standard error, and no line of standard output until the turn ends.
    rig.harness.then(card, "printf 'Session: s-1\\n' >&2; sleep 600");
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    wait("the session of a live run", || {
        rig.store.run(run.id).unwrap().session.filter(|id| id.as_str() == "s-1")
    })
    .await;
    engine.stop_run(run.id).unwrap();
    let run = rig.ended(run.id).await;
    assert_eq!(run.session.as_deref(), Some("s-1"));
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Stopped), Some(EndCause::ByHuman)));
    engine.shutdown().await;
}

/// Not one of the numbered: a harness that dies while a recalled run is given its grace. The grace is
/// long, so that only the death can end the run here.
#[tokio::test(flavor = "multi_thread")]
async fn a_crash_during_the_grace_of_a_recall_ends_the_run_recalled() {
    // What the harness does once told, and what the run ends as.
    let deaths = [
        ("exit 7", EndCause::Recalled),
        (
            r#"say '{"event":"error","kind":"api","detail":"overloaded"}'; exit 1"#,
            EndCause::Recalled,
        ),
        (r#"say '{"event":"blocked","tool":"Bash"}'; exit 1"#, EndCause::Recalled),
        // What a provider says of the login or the quota holds for every card: it is kept.
        (r#"say '{"event":"error","kind":"auth","detail":"no"}'; exit 1"#, EndCause::HarnessAuth),
        (
            r#"say '{"event":"error","kind":"limit","detail":"spent"}'; exit 1"#,
            EndCause::HarnessLimit,
        ),
    ];
    for (death, cause) in deaths {
        let rig = Rig::new();
        let card = rig.card_in(Status::Review, "qc");
        let up = rig.work(card).join("up");
        rig.harness
            .then(card, format!("started; echo up > {}; read -r told; {death}", up.display()));
        let engine = rig.start();
        engine.set_recall_grace_ms(60_000);
        let run = rig.run(card, 0).await;
        rig.read(&up).await;
        rig.store.move_card(&Actor::Human, card, Status::Backlog, None, None, 6).unwrap();
        assert_eq!(rig.ended(run.id).await.cause, Some(cause), "{death}");
        engine.shutdown().await;
    }
}

/// Not one of the numbered: a card handed over and then closed was not taken from its run.
#[tokio::test(flavor = "multi_thread")]
async fn a_crash_after_the_handover_of_a_closed_card_is_not_a_recall() {
    let rig = Rig::new();
    let card = rig.card();
    let up = rig.work(card).join("up");
    rig.harness.then(card, format!("started; echo up > {}; read -r go; exit 7", up.display()));
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    rig.read(&up).await;
    rig.deliver(&run);
    rig.store.move_card(&Actor::Human, card, Status::Done, None, None, 6).unwrap();
    send(&engine, run.id, "go").await;
    assert_eq!(rig.ended(run.id).await.cause, Some(EndCause::HarnessError));
    engine.shutdown().await;
}

/// Not one of the numbered: a freeze reaches the running session and does not end it.
#[tokio::test(flavor = "multi_thread")]
async fn a_freeze_is_told_to_the_running_session() {
    let rig = Rig::new();
    let card = rig.card();
    let work = rig.work(card);
    rig.harness.then(
        card,
        format!(
            "started; echo up > {0}/up; read -r told; printf '%s\\n' \"$told\" > {0}/told; read go; turn; hold",
            work.display()
        ),
    );
    let engine = rig.start();
    engine.set_recall_grace_ms(200);
    let run = rig.run(card, 0).await;
    rig.read(&work.join("up")).await;
    let freeze =
        NewFreeze { reason: "wait for me".into(), until_cards: Vec::new(), until_request: None };
    rig.store.freeze_card(&Actor::Lead, card, &freeze, 6).unwrap();
    assert!(rig.read(&work.join("told")).await.contains("frozen by lead: wait for me"));
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(rig.store.run(run.id).unwrap().ended_at.is_none(), "a freeze is not a recall");
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    assert_eq!(rig.ended(run.id).await.cause, Some(EndCause::Delivered));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t8_every_end_leaves_the_same_things_behind() {
    // What the script does after its work, what the test does, the cause, where the card stays.
    let ends = [
        ("read go; turn; hold", true, EndCause::Delivered, Status::Review),
        (
            r#"say '{"event":"error","kind":"auth","detail":"no"}'; exit 1"#,
            false,
            EndCause::HarnessAuth,
            Status::InProgress,
        ),
        ("sleep 600", false, EndCause::ByHuman, Status::InProgress),
    ];
    for (then, delivers, cause, status) in ends {
        let rig = Rig::new();
        let card = rig.card();
        let up = rig.work(card).join("up");
        rig.harness.then(
            card,
            format!("started; echo draft > uncommitted; echo up > {}; {then}", up.display()),
        );
        let engine = rig.start();
        let run = rig.run(card, 0).await;
        // The auth failure is over before anything can be asked of it.
        if cause != EndCause::HarnessAuth {
            rig.read(&up).await;
        }
        let token = wait("the launch", || rig.harness.launched(run.id).pop())
            .await
            .env
            .into_iter()
            .find(|(name, _)| name == "WZDR_TOKEN")
            .unwrap()
            .1;
        if delivers {
            assert!(rig.store.actor_for(&token).unwrap().is_some(), "a live run's token");
            rig.deliver(&run);
            send(&engine, run.id, "go").await;
        } else if cause == EndCause::ByHuman {
            engine.stop_run(run.id).unwrap();
        }
        let run = rig.ended(run.id).await;

        assert_eq!(run.cause, Some(cause));
        assert_eq!(rig.store.actor_for(&token).unwrap(), None, "{cause:?}: the token lives");
        assert_eq!(run.head_sha, engine.branch_tip(card).unwrap(), "{cause:?}");
        assert!(run.head_sha.is_some(), "{cause:?}");
        let run_dir = rig.home.join(format!("runs/{}", run.id));
        for gone in ["tmp", "wrap", "pid"] {
            assert!(!run_dir.join(gone).exists(), "{cause:?}: {gone} stays");
        }
        assert!(run_dir.join("log.jsonl").is_file() && run_dir.join("context").is_dir());
        let draft = std::fs::read_to_string(rig.worktree(card).join("uncommitted"));
        assert_eq!(draft.unwrap(), "draft\n", "{cause:?}");
        assert_eq!(rig.load(card).status, status, "{cause:?}");
        engine.shutdown().await;
    }
}

const REFUSED: &str = r#"say '{"event":"blocked","tool":"Bash","reason":"it was not granted"}'"#;

/// Not one of the numbered: a refused permission is the card's trouble. Nothing is tried again, and
/// the lead's digest names the tool.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_permission_ends_the_run_blocked_and_is_not_retried() {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, format!("started; {REFUSED}; turn; hold"));
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    let run = rig.ended(run.id).await;

    assert_eq!((run.outcome, run.cause), (Some(Outcome::Failed), Some(EndCause::Blocked)));
    assert_eq!(run.note.as_deref(), Some("permission refused: Bash — it was not granted"));
    assert!(!rig.kinds(card).contains(&"run.nudged".to_owned()));
    // A machine's failure would be waiting for its retry here.
    let why = plan(&engine.snapshot().unwrap()).why;
    assert_eq!(why[&card], Why::AlreadyRan { run: run.id, cause: EndCause::Blocked });
    let events = rig.store.events_after(0, usize::MAX).unwrap();
    let told = digest(&notices(
        &events,
        &[rig.load(card)],
        &why,
        &Default::default(),
        &Settings::default(),
    ));
    assert!(told.contains(&format!("card {card}: run {} blocked", run.id)), "{told}");
    assert!(told.contains("permission refused: Bash"), "{told}");
    engine.shutdown().await;
}

/// Not one of the numbered: the board is judged first, also when the process leaves by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_handed_over_in_spite_of_a_refusal_is_delivered() {
    let rig = Rig::new();
    let card = rig.card();
    let up = rig.work(card).join("up");
    let script = format!("started; {REFUSED}; echo up > {}; read -r go; exit 0", up.display());
    rig.harness.then(card, script);
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    rig.read(&up).await;
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    assert_eq!(rig.ended(run.id).await.cause, Some(EndCause::Delivered));
    engine.shutdown().await;
}

/// Whether a process of the group `pgid` is still there.
fn group_is_there(pgid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", "--", &format!("-{pgid}")])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success()
}

#[tokio::test(flavor = "multi_thread")]
async fn t8_a_message_after_the_last_step_is_journaled_not_delivered_whatever_the_end() {
    // The script after its last step the agent takes, the cause, and whether the test hands over.
    let ends = [
        ("turn", EndCause::Delivered, true),
        (
            r#"say '{"event":"error","kind":"auth","detail":"no"}'; exit 1"#,
            EndCause::HarnessAuth,
            false,
        ),
        ("sleep 600", EndCause::ByHuman, false),
    ];
    for (then, cause, delivers) in ends {
        let rig = Rig::new();
        rig.use_inbox();
        let card = rig.card();
        let (up, gate) = (rig.work(card).join("up"), rig.work(card).join("gate"));
        let wait_gate = if cause == EndCause::ByHuman {
            String::new()
        } else {
            format!("while [ ! -f {} ]; do sleep 0.05; done;", gate.display())
        };
        rig.scripts()
            .then(card, format!("started; echo up > {}; {wait_gate} {then}", up.display()));
        let engine = rig.start();
        let run = rig.run(card, 0).await;
        rig.read(&up).await;
        let pgid = wait("the process's identity", || {
            std::fs::read_to_string(rig.home.join(format!("runs/{}/pid", run.id))).ok()
        })
        .await;
        let pgid = pgid.split_whitespace().next().unwrap().to_owned();
        if delivers {
            rig.deliver(&run);
        }
        // Nothing of the agent's takes it: it is past its last step.
        send(&engine, run.id, "too late for you").await;
        if cause == EndCause::ByHuman {
            engine.stop_run(run.id).unwrap();
        } else {
            std::fs::write(&gate, "open").unwrap();
        }
        let run = rig.ended(run.id).await;
        assert_eq!(run.cause, Some(cause), "{cause:?}");
        let events = rig.store.events_after(0, usize::MAX).unwrap();
        let said: Vec<_> =
            events.iter().filter(|e| e.run_id == Some(run.id) && e.kind == "run.message").collect();
        assert_eq!(said.len(), 1, "{cause:?}: {said:?}");
        assert_eq!(said[0].data["delivered"], false, "{cause:?}");
        assert!(!group_is_there(&pgid), "{cause:?}: a process of the run's group is left");
        engine.shutdown().await;
    }
}

/// The process group of a run, as the engine wrote it down.
async fn group_of(rig: &Rig, run: &Run) -> String {
    let file = rig.home.join(format!("runs/{}/pid", run.id));
    let identity = rig.read(&file).await;
    identity.split_whitespace().next().unwrap().to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn t05_a_run_that_handed_over_and_stays_is_ended_after_its_grace() {
    let rig = Rig::new();
    let card = rig.card_in(Status::Todo, "qc");
    let up = rig.work(card).join("up");
    // A command that never returns, in the group of the session.
    rig.harness.then(card, format!("started; echo up > {}; sleep 600", up.display()));
    rig.harness.then(card, "started; hold");
    let engine = rig.start();
    engine.set_handover_grace_ms(1_000);
    let run = rig.run(card, 0).await;
    rig.read(&up).await;
    let pgid = group_of(&rig, &run).await;
    let handed = std::time::Instant::now();
    rig.deliver(&run);
    let run = rig.ended(run.id).await;
    assert!(handed.elapsed() >= Duration::from_secs(1), "the grace was not given");
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Succeeded), Some(EndCause::Delivered)));
    assert!(!group_is_there(&pgid), "a process of the run's group is left");
    assert_eq!(rig.run(card, 1).await.kind, RunKind::Review);
    engine.shutdown().await;

    // It leaves by itself first: as without a grace.
    let rig = Rig::new();
    let card = rig.card();
    let up = rig.work(card).join("up");
    rig.harness.then(card, format!("started; echo up > {}; read -r go; exit 7", up.display()));
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    rig.read(&up).await;
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Failed), Some(EndCause::HarnessError)));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t06_a_session_that_asked_and_stays_is_ended_asked() {
    let rig = Rig::new();
    let card = rig.card();
    let up = rig.work(card).join("up");
    rig.harness.then(card, format!("started; echo up > {}; sleep 600", up.display()));
    let engine = rig.start();
    engine.set_handover_grace_ms(500);
    let run = rig.run(card, 0).await;
    rig.read(&up).await;
    let ask = NewRequest {
        kind: RequestKind::Validation,
        text: "may I?".into(),
        form: RequestForm::default(),
        freeze: false,
    };
    rig.store.ask(&rig.agent(&run), card, &ask, 5).unwrap();
    // The card goes on changing: the grace runs from the first sight of the hand-over all the same.
    let run = wait("the end of a run whose card is busy", || {
        rig.store.comment(&Actor::Human, card, "still here?", 6).unwrap();
        Some(rig.store.run(run.id).unwrap()).filter(|r| r.ended_at.is_some())
    })
    .await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Succeeded), Some(EndCause::Asked)));
    engine.shutdown().await;
}

/// Not one of the numbered: a turn that ends takes the grace away. Here the request is answered
/// before the turn's end, which finds nothing handed over.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_ends_takes_the_grace_of_a_handover_away() {
    let rig = Rig::new();
    let card = rig.card();
    let up = rig.work(card).join("up");
    // After the nudge, a turn longer than the grace. The grace is wide: it runs from the first
    // sight of the request, and under load the ask, the withdrawal and the first line of input
    // may be far apart — a run ended Asked by then takes no input.
    rig.harness.then(
        card,
        format!(
            "started; echo up > {}; read -r go; turn; read -r nudge; sleep 8; turn; hold",
            up.display()
        ),
    );
    let engine = rig.start();
    engine.set_handover_grace_ms(6_000);
    let run = rig.run(card, 0).await;
    rig.read(&up).await;
    let ask = NewRequest {
        kind: RequestKind::Validation,
        text: "may I?".into(),
        form: RequestForm::default(),
        freeze: false,
    };
    let request = rig.store.ask(&rig.agent(&run), card, &ask, 5).unwrap();
    // Long enough for the run to see it, well within the grace.
    tokio::time::sleep(Duration::from_millis(300)).await;
    rig.store.withdraw(&rig.agent(&run), request.id, 6).unwrap();
    send(&engine, run.id, "go").await;
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Failed), Some(EndCause::NoDelivery)));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t07_a_run_frozen_and_thawed_leaves_at_every_end_what_any_run_leaves() {
    // What the script does once the freeze is over, whether the test hands over, the cause.
    let ends = [
        ("turn; hold", true, EndCause::Delivered),
        (
            r#"say '{"event":"error","kind":"auth","detail":"no"}'; exit 1"#,
            false,
            EndCause::HarnessAuth,
        ),
        ("sleep 600", false, EndCause::ByHuman),
    ];
    for (then, delivers, cause) in ends {
        let rig = Rig::new();
        let card = rig.card();
        let work = rig.work(card);
        rig.harness.then(
            card,
            format!(
                "started sess-7; echo up > {0}/up; read -r told; echo read > {0}/told; read -r go; \
                 {then}",
                work.display()
            ),
        );
        let engine = rig.start();
        let run = rig.run(card, 0).await;
        rig.read(&work.join("up")).await;
        let token = wait("the launch", || rig.harness.launched(run.id).pop())
            .await
            .env
            .into_iter()
            .find(|(name, _)| name == "WZDR_TOKEN")
            .unwrap()
            .1;
        let freeze =
            NewFreeze { reason: "wait".into(), until_cards: Vec::new(), until_request: None };
        rig.store.freeze_card(&Actor::Lead, card, &freeze, 6).unwrap();
        rig.read(&work.join("told")).await;
        rig.store.unfreeze_card(&Actor::Lead, card, 7).unwrap();
        if delivers {
            rig.deliver(&run);
        }
        send(&engine, run.id, "go").await;
        if cause == EndCause::ByHuman {
            engine.stop_run(run.id).unwrap();
        }
        let run = rig.ended(run.id).await;

        assert_eq!(run.cause, Some(cause));
        assert_eq!(rig.store.actor_for(&token).unwrap(), None, "{cause:?}: the token lives");
        assert_eq!(run.session.as_deref(), Some("sess-7"), "{cause:?}");
        let run_dir = rig.home.join(format!("runs/{}", run.id));
        for gone in ["tmp", "wrap", "pid"] {
            assert!(!run_dir.join(gone).exists(), "{cause:?}: {gone} stays");
        }
        engine.shutdown().await;
    }
}
