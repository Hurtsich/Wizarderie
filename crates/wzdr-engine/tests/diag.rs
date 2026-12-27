#![allow(clippy::unwrap_used, clippy::expect_used)]
//! What the diagnostic looks at, and the three words of a message's fate (plan I4 §8.5, §9.2).

mod support;

use std::process::Command;
use std::sync::atomic::Ordering;

use support::{Rig, git, wait};
use wzdr_core::model::{Actor, NewProject};
use wzdr_core::ports::{Delivery, EnginePort};

/// A project whose repository was made, then taken off the disk.
fn removed(rig: &Rig) {
    let gone = rig.root.join("gone");
    std::fs::create_dir_all(&gone).unwrap();
    git(&gone, &["init", "-q", "-b", "main"]);
    let project = NewProject {
        slug: "gone".into(),
        name: "Gone".into(),
        repo: gone.display().to_string(),
        main_branch: Some("main".into()),
        verify_cmd: None,
    };
    rig.store.create_project(&Actor::Human, &project, 1).unwrap();
    std::fs::remove_dir_all(&gone).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn t08_the_facts_name_a_repository_that_is_gone_and_start_nothing() {
    let rig = Rig::new();
    removed(&rig);
    // The daily copy is written by the dispatcher as it starts: a folder that cannot be made, a
    // board with no copy yet.
    std::fs::write(rig.home.join("backups"), "in the way").unwrap();
    let engine = rig.start();

    let facts = engine.diag_facts(true, false).unwrap();
    let of = |project: &str| facts.repos.iter().find(|r| r.project == project).unwrap();
    assert!(of("demo").problem.is_none(), "{:?}", of("demo"));
    let problem = of("gone").problem.as_deref().unwrap();
    assert!(problem.contains("gone"), "git's sentence is said: {problem}");
    assert_eq!(of("gone").name, None, "the project's own repository");
    assert_eq!(facts.last_backup_at, None);
    assert_eq!((facts.version.as_str(), facts.tick_ms), ("test", 100));
    assert!(facts.db_bytes > 0 && facts.started_at > 0);
    assert!((facts.lead_present, facts.lead_armed) == (true, false));
    assert!(
        facts.skills.iter().all(|skill| !skill.edited && !skill.oversize),
        "{:?}",
        facts.skills
    );

    // Asking again probes and launches nothing.
    let probed = rig.harness.probes.load(Ordering::Relaxed);
    let again = engine.diag_facts(true, false).unwrap();
    assert_eq!(again.repos, facts.repos);
    assert_eq!(rig.harness.probes.load(Ordering::Relaxed), probed);
    assert!(rig.store.runs(None, false).unwrap().is_empty());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t08b_the_housekeeping_copy_is_the_last_backup() {
    let rig = Rig::new();
    let engine = rig.start();
    let facts = wait("the day's copy", || {
        Some(engine.diag_facts(false, false).unwrap())
            .filter(|facts| facts.last_backup_at.is_some())
    })
    .await;
    let written = facts.last_backup_at.unwrap();
    assert!((facts.now - written).abs() < 60_000, "{written} against {}", facts.now);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t09_a_message_is_written_queued_or_not_delivered() {
    for inbox in [false, true] {
        let rig = Rig::new();
        if inbox {
            rig.use_inbox();
        }
        let card = rig.card();
        let work = rig.work(card);
        rig.scripts().then(card, format!("started; echo up > {}/up; sleep 30", work.display()));
        let engine = rig.start();
        let run = rig.run(card, 0).await;
        rig.read(&work.join("up")).await;
        let want = if inbox { Delivery::Queued } else { Delivery::Written };
        assert_eq!(engine.message_run(run.id, "hello").unwrap(), want, "inbox: {inbox}");

        engine.stop_run(run.id).unwrap();
        rig.ended(run.id).await;
        assert_eq!(engine.message_run(run.id, "late").unwrap(), Delivery::None, "inbox: {inbox}");
        engine.shutdown().await;
    }
}

/// A script speaks as soon as it is started. Here the engine is held just after the start, on the
/// write of the run's `pid` file (a named pipe nobody reads yet): the input is there already.
/// The held write occupies a worker, so a second one is needed to keep the timers running: the
/// default is one per CPU.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn t09c_a_session_that_has_spoken_takes_a_message() {
    let rig = Rig::new();
    let card = rig.card();
    let work = rig.work(card);
    let run_dir = rig.home.join("runs/1");
    std::fs::create_dir_all(&run_dir).unwrap();
    let pid = run_dir.join("pid");
    assert!(Command::new("mkfifo").arg(&pid).status().unwrap().success());
    rig.scripts().then(card, format!("started; echo up > {}/up; sleep 30", work.display()));
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    assert_eq!(run.id, 1, "the pipe is this run's");
    rig.read(&work.join("up")).await;
    let delivery = engine.message_run(run.id, "hello").unwrap();
    // Releases the engine, before anything can fail and leave it held.
    std::fs::read_to_string(&pid).unwrap();
    assert_eq!(delivery, Delivery::Written);

    engine.stop_run(run.id).unwrap();
    rig.ended(run.id).await;
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t09b_the_adapters_declare_what_they_can() {
    let rig = Rig::new();
    let engine = rig.start();
    let caps = engine.harness_caps();
    let script = caps.iter().find(|c| c.id == "script").unwrap();
    assert_eq!((script.steer.as_str(), script.resume, script.usage), ("stdin", true, true));
    assert_eq!(script.login, None);
    assert!(caps.iter().any(|c| c.id == "claude-code"));
    assert_eq!(engine.config().config, Rig::config());
    engine.shutdown().await;
}
