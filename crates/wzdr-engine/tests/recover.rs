#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A stop of the server, and what the next start does with what it finds.

mod support;

use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use support::{Rig, wait};
use wzdr_core::model::{EndCause, Outcome, RunKind};
use wzdr_core::snapshot::Launch;

#[tokio::test(flavor = "multi_thread")]
async fn t15_a_shutdown_stops_the_runs_and_the_next_start_resumes_them() {
    let rig = Rig::new();
    let card = rig.card();
    let up = rig.work(card).join("up");
    rig.harness.then(card, format!("started sess-15; echo up > {}; sleep 600", up.display()));
    rig.harness.then(card, "started sess-15; sleep 600");
    let engine = rig.start();
    let first = rig.run(card, 0).await;
    rig.read(&up).await;
    wait("the session", || rig.store.run(first.id).unwrap().session).await;

    engine.shutdown().await;
    let first = rig.store.run(first.id).unwrap();
    assert_eq!(
        (first.outcome, first.cause),
        (Some(Outcome::Stopped), Some(EndCause::ServerShutdown))
    );
    engine.shutdown().await;

    let before = rig.store.last_event_id().unwrap();
    let engine = rig.start();
    let events = rig.store.events_after(before, usize::MAX).unwrap();
    assert!(events.iter().any(|e| e.kind == "server.recovered"), "{events:?}");
    let second = rig.run(card, 1).await;
    assert_eq!(second.resumed_from, Some(first.id));
    let launch = wait("the launch", || rig.harness.launched(second.id).pop()).await;
    assert_eq!(launch.resume.as_deref(), Some("sess-15"));
    assert!(launch.first_message.contains("the server stopped"), "{}", launch.first_message);
    engine.shutdown().await;
}

/// A process group of its own, killed when the test lets go of it, whatever the test says.
struct Left(Child);

impl Drop for Left {
    fn drop(&mut self) {
        // The leader may be gone and its child not: the group keeps its id while it has a member,
        // and an empty one is only refused.
        let group = format!("-{}", self.0.id());
        let _ = Command::new("kill").args(["-KILL", "--", &group]).stderr(Stdio::null()).status();
        let _ = self.0.wait();
    }
}

/// The fields of `/proc/<pid>/stat` after the program's name: the state first.
fn stat(pid: u32) -> Option<Vec<String>> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    Some(stat.rsplit_once(')')?.1.split_whitespace().map(str::to_owned).collect())
}

/// A leader and its child in a group of their own: the leader, the child's id, and what the run's
/// folder says of the leader.
async fn left_behind(file: &Path) -> (Left, u32, String) {
    let script = format!("sleep 600 & echo $! > '{}'; wait", file.display());
    let mut command = Command::new("sh");
    command.args(["-c", &script]).process_group(0);
    // A child that survives must not hold the test's own output open.
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let leader = Left(command.spawn().unwrap());
    let child = wait("the child of the group", || {
        std::fs::read_to_string(file).ok()?.strip_suffix('\n')?.parse().ok()
    })
    .await;
    let started = stat(leader.0.id()).unwrap().swap_remove(19);
    (leader, child, started)
}

#[tokio::test(flavor = "multi_thread")]
async fn t16_a_run_found_open_has_its_process_killed_and_is_closed() {
    let rig = Rig::new();
    rig.setting("dispatcher.paused", "on");
    let claim = |card: i64, instance: u32| {
        let launch = Launch {
            card,
            kind: RunKind::Work,
            role: Some("worker".into()),
            instance: Some(instance),
            harness: Some("script".into()),
            entry_seq: rig.load(card).entry_seq,
            resumed_from: None,
            session: None,
            sandboxed: true,
            trial: false,
        };
        rig.store.claim_run(&launch, 5).unwrap().run
    };
    let record = |run: i64, pid: u32, started: &str| {
        let dir = rig.home.join(format!("runs/{run}"));
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        std::fs::write(dir.join("pid"), format!("{pid} {started}\n")).unwrap();
    };
    let (killed, spared) = (claim(rig.card(), 1), claim(rig.card(), 2));
    let (mut survivor, child, started) = left_behind(&rig.root.join("survivor")).await;
    record(killed.id, survivor.0.id(), &started);
    // The id is another process's now: it started at another time.
    let (mut stranger, _, _) = left_behind(&rig.root.join("stranger")).await;
    record(spared.id, stranger.0.id(), "1");

    // A review's worktree left behind, under its card's name and under the run's, as it was before.
    let left = [format!("review/review-{}", killed.card_id), format!("review/run-{}", spared.id)];
    let left = left.map(|name| rig.home.join(name));
    for folder in &left {
        std::fs::create_dir_all(folder).unwrap();
    }

    let engine = rig.start();
    for folder in &left {
        assert!(!folder.exists(), "{} stays", folder.display());
    }
    let status = wait("the process of the open run to be killed at start", || {
        survivor.0.try_wait().unwrap()
    })
    .await;
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    wait("the child of that process to be killed with its group", || {
        stat(child).is_none_or(|fields| fields[0] == "Z").then_some(())
    })
    .await;
    assert_eq!(stranger.0.try_wait().unwrap(), None, "a process that is not the run's was killed");
    for run in [killed.id, spared.id] {
        let run = rig.store.run(run).unwrap();
        assert_eq!(run.cause, Some(EndCause::ServerShutdown));
        assert!(!rig.home.join(format!("runs/{}/tmp", run.id)).exists());
    }
    let events = rig.store.events_after(0, usize::MAX).unwrap();
    let recovered = events.iter().find(|e| e.kind == "server.recovered").unwrap();
    assert_eq!(recovered.data["runs"], serde_json::json!([killed.id, spared.id]));
    engine.shutdown().await;
}

/// Not one of the numbered: the day's backup and the old run folders.
#[tokio::test(flavor = "multi_thread")]
async fn the_day_makes_a_backup_and_removes_old_runs() {
    let rig = Rig::new();
    let old = rig.home.join("runs/77");
    std::fs::create_dir_all(&old).unwrap();
    let long_ago = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    std::fs::File::open(&old).unwrap().set_modified(long_ago).unwrap();
    let backups = rig.home.join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    for day in 1..=15 {
        std::fs::write(backups.join(format!("wzdr-daily-{day}.db")), "").unwrap();
    }
    std::fs::write(backups.join("wzdr-before-0001-1.db"), "").unwrap();
    let engine = rig.start();

    wait("the clean-up", || (!old.exists()).then_some(())).await;
    let names: Vec<String> = std::fs::read_dir(&backups)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let daily = names.iter().filter(|n| n.starts_with("wzdr-daily-")).count();
    assert_eq!(daily, 14, "{names:?}");
    assert!(!names.contains(&"wzdr-daily-2.db".to_owned()), "{names:?}");
    assert!(names.contains(&"wzdr-before-0001-1.db".to_owned()), "{names:?}");
    engine.shutdown().await;
}
