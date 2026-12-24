#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A run that goes its way: delivered, nudged, asking, messaged, and what it sees.

mod support;

use std::sync::Arc;

use support::{Rig, ScriptHarness, git, sandbox, send, wait};
use wzdr_core::dispatch::plan;
use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, CardId, Choice, EndCause, Field, FieldKind, FieldValue, NewFreeze, NewGesture,
    NewRequest, Outcome, RequestAnswer, RequestForm, RequestKind, RunKind, SandboxMode, Status,
    Verdict,
};
use wzdr_core::ports::{Delivery, EnginePort};
use wzdr_core::snapshot::Why;
use wzdr_engine::{Engine, EngineConfig};
use wzdr_git::Repo;
use wzdr_harness::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HarnessSet, HostEnv, LeadContext,
    LeadSpec, ParseState, Probe, RunContext, SessionEnd, SessionEvent,
};
use wzdr_sandbox::{Access, Mount, SandboxNeeds};
use wzdr_store::Store;

#[tokio::test(flavor = "multi_thread")]
async fn t1_a_todo_card_is_claimed_runs_in_its_worktree_and_is_delivered() {
    let rig = Rig::new();
    let card = rig.card();
    let work = rig.work(card);
    rig.harness
        .then(card, format!("started sess-1; pwd > {}/where; read go; turn; hold", work.display()));
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    assert_eq!((run.kind, run.role.as_deref()), (RunKind::Work, Some("worker")));
    assert_eq!(rig.read(&work.join("where")).await.trim(), rig.worktree(card).to_str().unwrap());
    wait("the session", || rig.store.run(run.id).unwrap().session).await;
    assert_eq!(rig.load(card).status, Status::InProgress);

    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Succeeded), Some(EndCause::Delivered)));
    assert_eq!(run.session.as_deref(), Some("sess-1"));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t2_a_turn_with_nothing_delivered_is_nudged_once() {
    let rig = Rig::new();
    let card = rig.card();
    let nudge = rig.work(card).join("nudge");
    rig.harness.then(
        card,
        format!(
            "started; turn; read -r line; printf '%s\\n' \"$line\" > {}; turn; hold",
            nudge.display()
        ),
    );
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Failed), Some(EndCause::NoDelivery)));
    assert!(rig.read(&nudge).await.contains("You ended your turn without handing over"));
    let nudged = rig.kinds(card).into_iter().filter(|kind| kind == "run.nudged").count();
    assert_eq!(nudged, 1);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t3_a_request_asked_ends_the_run_asked() {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, "started; read go; turn; hold");
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    wait("the first launch", || rig.harness.launched(run.id).pop()).await;
    let ask = NewRequest {
        kind: RequestKind::Validation,
        text: "may I?".into(),
        form: RequestForm::default(),
        freeze: false,
    };
    rig.store.ask(&rig.agent(&run), card, &ask, 5).unwrap();
    send(&engine, run.id, "go").await;
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Succeeded), Some(EndCause::Asked)));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frozen_gesture_ends_the_run_asked_and_its_being_done_launches_again() {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, "started s-gesture; read go; turn; hold");
    rig.harness.then(card, "started; hold");
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    wait("the first launch", || rig.harness.launched(run.id).pop()).await;
    let gesture = NewGesture {
        title: "Plug the cable".into(),
        description: "Plug it in; unplug it to undo.".into(),
        freeze: true,
    };
    let gesture = rig.store.ask_gesture(&rig.agent(&run), card, &gesture, 5).unwrap();
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Succeeded), Some(EndCause::Asked)));

    // After the run ended, by the real clock the engine reads.
    let later = 4_000_000_000_000;
    rig.store.move_card(&Actor::Human, gesture.id, Status::Done, None, None, later).unwrap();
    let again = rig.run(card, 1).await;
    let launch = wait("the second launch", || rig.harness.launched(again.id).pop()).await;
    engine.shutdown().await;
    assert_eq!(launch.resume.as_deref(), Some("s-gesture"));
    assert!(
        launch.first_message.contains("The gesture « Plug the cable » is done."),
        "{}",
        launch.first_message
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn t7_a_message_reaches_a_live_run_and_none_that_is_over() {
    let rig = Rig::new();
    let card = rig.card();
    let work = rig.work(card);
    rig.harness.then(
        card,
        format!(
            "started; echo up > {0}/up; read -r line; printf '%s\\n' \"$line\" > {0}/got; read go; turn; hold",
            work.display()
        ),
    );
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    rig.read(&work.join("up")).await;
    send(&engine, run.id, "stop and \"look\"").await;
    assert_eq!(rig.read(&work.join("got")).await.trim(), r#"{"text":"stop and \"look\""}"#);
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    rig.ended(run.id).await;

    let late = engine.message_run(run.id, "too late");
    assert_eq!(late, Ok(Delivery::None), "a run that is over takes nothing");
    assert!(matches!(engine.stop_run(run.id), Err(Error::Conflict(_))));
    assert!(matches!(engine.message_run(999, "nobody"), Err(Error::NotFound(_))));
    let log = engine.run_log(run.id, 1).unwrap();
    assert_eq!(log, [r#"wzdr-fake {"event":"turn_ended"}"#]);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t9_the_usage_of_a_run_is_the_sum_of_its_processes_last_counts() {
    let rig = Rig::new();
    let card = rig.card();
    // The first process leaves after its turn: the nudge resumes its session in a second one.
    rig.harness.then(card, "started sess-9; usage 7; usage 10; turn; exit 0");
    rig.harness.then(card, "started sess-9; usage 5; read go; turn; hold");
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    wait("the second process", || (rig.harness.launched(run.id).len() == 2).then_some(())).await;
    let second = rig.harness.launched(run.id).remove(1);
    assert_eq!(second.resume.as_deref(), Some("sess-9"));
    assert!(second.first_message.starts_with("You ended your turn"), "{}", second.first_message);
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    let run = rig.ended(run.id).await;
    assert_eq!(run.cause, Some(EndCause::Delivered));
    assert_eq!(run.usage.input_tokens, 15);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t10_the_sandbox_of_a_work_run_and_of_a_review_run() {
    if !sandbox() {
        return;
    }
    let rig = Rig::new();
    let card = rig.card_in(Status::Todo, "qc");
    let work = rig.work(card);
    let secret = rig.root.join("secret");
    std::fs::write(&secret, "the user's\n").unwrap();
    // Another live card with a commit of its own: its branch is in the folder the sandbox shows, its
    // objects in its own store.
    another_card(&rig, 999);
    let other = rig.home.join("objects/card-999");
    let own = rig.home.join(format!("objects/card-{card}"));
    let git_dir = rig.repo.join(".git");
    let alternates = rig.repo.join(".git/objects/info/alternates");
    std::fs::write(rig.repo.join(".env"), "KEY=value\n").unwrap();

    let (w, repo, secret) = (work.display(), rig.repo.display(), secret.display());
    let token = rig.home.join("lead.token");
    rig.harness.then(
        card,
        format!(
            r#"started
{{
  echo "home=$HOME entries=$(ls -A "$HOME" | wc -l)"
  cat {secret} 2>/dev/null || echo no-secret
  cat {token} 2>/dev/null || echo no-token
  echo "env=[$(cat {repo}/.env)]"
  (echo x >> {repo}/README.md) 2>/dev/null || echo readme-read-only
  echo y > made && git add made && git commit -qm made && echo committed
  git log --all --format=%s 2>&1 | grep -x theirs
  git branch -v 2>&1 >/dev/null
  (echo x > {other}/probe) 2>/dev/null || echo other-store-read-only
  command -v wzdr
  echo end
}} > {w}/seen
read go; turn; hold"#,
            token = token.display(),
            other = other.display()
        ),
    );
    let author = rig.worktree(card);
    rig.harness.then(
        card,
        format!(
            r#"started
{{
  pwd
  git rev-parse HEAD
  echo z > scratch && echo wrote
  (echo no >> {a}/made) 2>/dev/null || echo author-read-only
  mkdir __pycache__ && touch __pycache__/m.pyc
  (mkdir {a}/__pycache__) 2>/dev/null || echo author-takes-no-file
  git commit -q --allow-empty -m x 2>/dev/null || echo no-commit
  git log --all --format=%s 2>&1 | grep -x theirs
  (echo x > {g}/refs/heads/card/probe) 2>/dev/null || echo refs-read-only
  (echo x > {own}/probe) 2>/dev/null || echo store-read-only
  (echo x > {g}/worktrees/card-{card}/probe) 2>/dev/null || echo admin-read-only
  (echo x > {other}/probe) 2>/dev/null || echo other-store-read-only
  echo end
}} > {w}/review
read go; turn; hold"#,
            a = author.display(),
            g = git_dir.display(),
            own = own.display(),
            other = other.display()
        ),
    );
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    let seen = wait("what the worker saw", || {
        std::fs::read_to_string(work.join("seen")).ok().filter(|t| t.ends_with("end\n"))
    })
    .await;
    assert_eq!(
        seen,
        "home=/home/agent entries=0\nno-secret\nno-token\nenv=[]\nreadme-read-only\ncommitted\ntheirs\nother-store-read-only\n\
         /opt/wzdr/bin/wzdr\nend\n"
    );
    assert!(engine.reviewed_sha(run.id).unwrap().is_none());
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    assert_eq!(rig.ended(run.id).await.cause, Some(EndCause::Delivered));
    let tip = engine.branch_tip(card).unwrap().unwrap();

    let review = rig.run(card, 1).await;
    assert_eq!(review.kind, RunKind::Review);
    let seen = wait("what the reviewer saw", || {
        std::fs::read_to_string(work.join("review")).ok().filter(|t| t.ends_with("end\n"))
    })
    .await;
    let tree = rig.home.join(format!("review/review-{card}"));
    assert_eq!(
        seen,
        format!(
            "{}\n{tip}\nwrote\nauthor-read-only\nauthor-takes-no-file\nno-commit\ntheirs\nrefs-read-only\n\
             store-read-only\nadmin-read-only\nother-store-read-only\nend\n",
            tree.display()
        )
    );
    assert_eq!(engine.reviewed_sha(review.id).unwrap(), Some(tip.clone()));
    assert!(tree.join("scratch").is_file());
    assert_eq!(std::fs::read_to_string(author.join("made")).unwrap(), "y\n");

    let reviewer = rig.agent(&review);
    rig.store.review_card(&reviewer, card, Verdict::Approve, None, Some(&tip), 6).unwrap();
    send(&engine, review.id, "go").await;
    let review = rig.ended(review.id).await;
    assert_eq!(review.cause, Some(EndCause::Delivered));
    assert_eq!(review.head_sha, Some(tip.clone()));
    assert!(!tree.exists());
    // What the reviewer left is gone with its worktree: the merge finds the author's clean.
    assert_eq!(git(&author, &["status", "--porcelain"]), "");
    // The repository, the author's and the other card's: the review's is gone.
    assert_eq!(git(&rig.repo, &["worktree", "list"]).lines().count(), 3);
    assert_eq!(engine.reviewed_sha(review.id).unwrap(), None);
    // The host still sees every store.
    assert!(std::fs::read_to_string(&alternates).unwrap().contains("card-999"));
    engine.shutdown().await;
}

/// Hermes, for one, binds a session to the folder it was started in: the review that resumes it
/// must be in that folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_review_resumes_in_the_folder_of_the_first() {
    let rig = Rig::new();
    let card = rig.card_in(Status::Todo, "qc");
    for session in ["s-work", "s-review", "s-work", "s-review"] {
        rig.harness.then(card, format!("started {session}; read go; turn; hold"));
    }
    let engine = rig.start();
    let mut reviews = Vec::new();
    for (n, verdict) in [Verdict::Changes, Verdict::Approve].into_iter().enumerate() {
        let work = rig.run(card, 2 * n).await;
        wait("the work session", || rig.store.run(work.id).unwrap().session).await;
        rig.deliver(&work);
        send(&engine, work.id, "go").await;
        rig.ended(work.id).await;

        let review = rig.run(card, 2 * n + 1).await;
        assert_eq!(review.kind, RunKind::Review);
        wait("the review session", || rig.store.run(review.id).unwrap().session).await;
        let launch = wait("the launch", || rig.harness.launched(review.id).pop()).await;
        let tip = engine.branch_tip(card).unwrap().unwrap();
        if n == 0 {
            // git names a worktree's admin folder after its path, with a number when the name is
            // taken: a review must not take the name another card's worktree is bound to (1, then 11).
            another_card(&rig, card * 10 + 1);
        }
        let reviewer = rig.agent(&review);
        rig.store.review_card(&reviewer, card, verdict, Some("read"), Some(&tip), 6).unwrap();
        send(&engine, review.id, "go").await;
        rig.ended(review.id).await;
        reviews.push(launch);
    }
    assert_eq!(reviews[1].resume.as_deref(), Some("s-review"));
    assert_eq!(reviews[1].workdir, reviews[0].workdir);
    engine.shutdown().await;
}

/// A card of the repository with one commit, `theirs`, made as its agent makes it.
fn another_card(rig: &Rig, id: i64) {
    let repo = wzdr_git::Repo::open(&rig.repo, "main").unwrap();
    repo.ensure_excluded().unwrap();
    let objects = rig.home.join("objects");
    std::fs::create_dir_all(&objects).unwrap();
    let ws = repo.workspace(id, &objects);
    repo.prepare(&ws).unwrap();
    std::fs::write(ws.path.join("theirs"), "theirs\n").unwrap();
    for args in [&["add", "theirs"][..], &["commit", "-qm", "theirs"]] {
        let env = repo.work_mounts(&ws, "worker").env;
        let mut command = std::process::Command::new("git");
        let out = command.current_dir(&ws.path).envs(env).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn t11_a_role_without_a_sandbox_sees_the_host_and_is_journaled() {
    let rig = Rig::with(SandboxMode::Off);
    let card = rig.card();
    let secret = rig.root.join("secret");
    std::fs::write(&secret, "the host's\n").unwrap();
    let seen = rig.work(card).join("seen");
    rig.harness.then(
        card,
        format!("started; cat {} > {}; read go; turn; hold", secret.display(), seen.display()),
    );
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    assert!(!run.sandboxed);
    assert_eq!(rig.read(&seen).await, "the host's\n");
    assert!(rig.kinds(card).contains(&"run.unsandboxed".to_owned()));
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    assert_eq!(rig.ended(run.id).await.cause, Some(EndCause::Delivered));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t12_a_new_card_does_not_take_over_the_branch_of_a_lost_one() {
    let rig = Rig::new();
    let card = rig.card();
    // What a restored backup leaves: the branch and worktree of a card the board no longer knows,
    // under the number the new card got.
    another_card(&rig, card);
    let work = rig.work(card);
    rig.harness.then(
        card,
        format!(
            "started sess-1; test ! -e theirs && echo clean > {}/clean; turn; hold",
            work.display()
        ),
    );
    let engine = rig.start();

    rig.run(card, 0).await;
    wait("a worktree without the lost card's file", || {
        std::fs::read_to_string(work.join("clean")).ok()
    })
    .await;
    let kept = git(&rig.repo, &["branch", "--list", "lost/card-*", "--format=%(refname:short)"]);
    assert!(kept.starts_with(&format!("lost/card-{card}-")), "{kept}");
    assert_eq!(git(&rig.repo, &["rev-list", "--count", &format!("main..card/{card}")]).trim(), "0");
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t17_a_run_resumed_after_an_answer_is_told_the_labels_and_the_text() {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, "started s-ask; read go; turn; hold");
    rig.harness.then(card, "started; hold");
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    wait("the first launch", || rig.harness.launched(run.id).pop()).await;
    let option = |id: &str, label: &str, recommended| Choice {
        id: id.into(),
        label: label.into(),
        implies: String::new(),
        pros: vec![],
        cons: vec![],
        recommended,
    };
    let ask = NewRequest {
        kind: RequestKind::Decision,
        text: "Which width?".into(),
        form: RequestForm {
            options: vec![
                option("keep", "Keep 11 mm", false),
                option("wider", "Go to 12 mm", true),
            ],
            why: "cheap".into(),
            fields: vec![Field {
                id: "by_when".into(),
                label: "Needed by".into(),
                kind: FieldKind::Text,
                required: false,
            }],
            ..Default::default()
        },
        freeze: true,
    };
    let request = rig.store.ask(&rig.agent(&run), card, &ask, 5).unwrap();
    let run = rig.ended(run.id).await;
    assert_eq!(run.cause, Some(EndCause::Asked));

    let mut answer = RequestAnswer {
        choice: Some("wider".into()),
        values: Default::default(),
        text: Some("Print them on the grey filament.".into()),
    };
    answer.values.insert("by_when".into(), FieldValue::Text("Friday".into()));
    // After the run ended, by the real clock the engine reads.
    let later = 4_000_000_000_000;
    rig.store.answer(&wzdr_core::model::Actor::Human, request.id, &answer, later).unwrap();

    let again = rig.run(card, 1).await;
    let launch = wait("the second launch", || rig.harness.launched(again.id).pop()).await;
    engine.shutdown().await;
    assert_eq!(launch.resume.as_deref(), Some("s-ask"));
    let said = "Your request « Which width? » was answered: Go to 12 mm — Needed by: Friday — \
                Print them on the grey filament.";
    assert!(launch.first_message.contains(said), "{}", launch.first_message);
}

/// A script's line that writes what it was told, as a file of the card's kitchen.
fn hears(work: &std::path::Path, name: &str) -> String {
    format!("inbox_wait > {}/{name}", work.display())
}

#[tokio::test(flavor = "multi_thread")]
async fn t5_a_session_told_through_a_file_has_the_inbox_the_mount_and_the_variable() {
    let rig = Rig::new();
    rig.use_inbox();
    let card = rig.card();
    let work = rig.work(card);
    rig.scripts().then(
        card,
        format!(
            "started; [ -f \"$WZDR_INBOX\" ] && echo yes > {0}/there; echo \"$WZDR_INBOX\" > {0}/var; \
             touch \"$(dirname \"$WZDR_INBOX\")/probe\" && echo yes > {0}/writable; echo up > {0}/up; \
             {1}; turn; hold",
            work.display(),
            hears(&work, "got"),
        ),
    );
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    rig.read(&work.join("up")).await;
    let steer = rig.home.join(format!("runs/{}/steer", run.id));
    assert_eq!(rig.read(&work.join("there")).await.trim(), "yes", "no inbox before the process");
    assert_eq!(rig.read(&work.join("var")).await.trim(), steer.join("inbox").to_str().unwrap());
    // The folder is mounted read-write at its own path, or the process runs on the host.
    assert_eq!(rig.read(&work.join("writable")).await.trim(), "yes");
    assert!(steer.join("probe").is_file());

    // Handed over before the message that lets the script end its turn.
    rig.deliver(&run);
    send(&engine, run.id, "look at the other file").await;
    let got = rig.read(&work.join("got")).await;
    assert!(got.contains(r#"{"text":"look at the other file"}"#), "{got}");
    let run = rig.ended(run.id).await;
    assert_eq!(run.cause, Some(EndCause::Delivered));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t6_a_freeze_is_told_to_a_session_told_through_a_file() {
    let rig = Rig::new();
    rig.use_inbox();
    let card = rig.card();
    let work = rig.work(card);
    rig.scripts().then(
        card,
        format!("started; echo up > {}/up; {}; turn; hold", work.display(), hears(&work, "told")),
    );
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    rig.read(&work.join("up")).await;
    rig.deliver(&run);
    let freeze = NewFreeze { reason: "wait".into(), until_cards: Vec::new(), until_request: None };
    rig.store.freeze_card(&Actor::Lead, card, &freeze, 6).unwrap();
    let told = rig.read(&work.join("told")).await;
    assert!(told.contains("The card was frozen by lead: wait"), "{told}");
    assert_eq!(rig.ended(run.id).await.cause, Some(EndCause::Delivered));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t9_what_a_run_needs_is_asked_for_each_process_with_or_without_a_sandbox() {
    for mode in [SandboxMode::Off, SandboxMode::Enforced] {
        if mode == SandboxMode::Enforced && !sandbox() {
            continue;
        }
        let rig = Rig::with(mode);
        let shared = rig.root.join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        *rig.harness.extra_needs.lock().unwrap() = Some(SandboxNeeds {
            mounts: vec![Mount {
                host: shared.clone(),
                guest: shared.clone(),
                access: Access::ReadWrite,
            }],
            env: vec![("WZDR_PROOF".into(), "of the run".into())],
            network: false,
        });
        let card = rig.card();
        let work = rig.work(card);
        // The first process ends its turn with nothing delivered: the session is resumed once.
        rig.harness.then(
            card,
            format!("started s-1; echo \"$WZDR_PROOF\" > {}/proof; turn", work.display()),
        );
        rig.harness.then(
            card,
            format!(
                "started s-1; echo \"$WZDR_PROOF\" > {0}/proof2; echo mounted > {1}/seen; turn",
                work.display(),
                shared.display()
            ),
        );
        let engine = rig.start();
        let run = rig.run(card, 0).await;
        let run = rig.ended(run.id).await;
        assert_eq!(run.cause, Some(EndCause::NoDelivery), "{mode:?}");
        assert_eq!(rig.read(&work.join("proof")).await.trim(), "of the run", "{mode:?}");
        assert_eq!(rig.read(&work.join("proof2")).await.trim(), "of the run", "{mode:?}");
        assert_eq!(std::fs::read_to_string(shared.join("seen")).unwrap().trim(), "mounted");
        let calls = rig.harness.needs_calls.lock().unwrap().clone();
        assert_eq!(calls, [(run.id, None), (run.id, Some("s-1".to_owned()))], "{mode:?}");
        engine.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn t10_the_parse_state_carries_the_clock_of_the_engine() {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, "started; usage 3; turn");
    let before =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()
            as i64;
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    rig.ended(run.id).await;
    let after =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()
            as i64;
    engine.shutdown().await;
    let clock = rig.harness.clock.lock().unwrap().clone();
    assert!(clock.len() >= 3, "{clock:?}");
    assert!(
        clock.iter().all(|at| (before..=after).contains(at)),
        "{clock:?} not in {before}..{after}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn t13_a_run_finds_the_current_specification_in_its_context_folder() {
    let rig = Rig::new();
    let engine = rig.start();
    let save = |text: &str, base: u32| {
        let new =
            wzdr_core::model::NewSpec { text: text.into(), base_version: base, note: "n".into() };
        rig.store.save_spec(&Actor::Human, "demo", &new, 5).unwrap();
    };
    let context = |run: &wzdr_core::model::Run| rig.home.join(format!("runs/{}/context", run.id));

    // A project with no version: no file, no section.
    let first = rig.card();
    rig.harness.then(first, "started; hold");
    let none = rig.run(first, 0).await;
    let launched = wait("the first launch", || rig.harness.launched(none.id).pop()).await;
    assert!(!context(&none).join("spec.md").exists());
    assert!(!launched.first_message.contains("## Context"), "{}", launched.first_message);
    // The worker runs two at a time: this one makes room.
    engine.stop_run(none.id).unwrap();
    rig.ended(none.id).await;

    // A version: the file holds its text, the message names it.
    save("# Version one", 0);
    let second = rig.card();
    rig.harness.then(second, "started; hold");
    engine.poke();
    let run = rig.run(second, 0).await;
    let launched = wait("the second launch", || rig.harness.launched(run.id).pop()).await;
    let path = context(&run).join("spec.md");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Version one");
    let line =
        format!("- The project's specification, version 1: `{}`. Read it when", path.display());
    assert!(launched.first_message.contains(&line), "{}", launched.first_message);
    let at = |needle: &str| launched.first_message.find(needle).unwrap();
    assert!(at("## Context") < at("## Skills"), "{}", launched.first_message);
    engine.stop_run(run.id).unwrap();
    rig.ended(run.id).await;

    // A run started after a new version finds the new one.
    save("# Version two", 1);
    let third = rig.card();
    rig.harness.then(third, "started; hold");
    engine.poke();
    let run = rig.run(third, 0).await;
    wait("the third launch", || rig.harness.launched(run.id).pop()).await;
    assert_eq!(std::fs::read_to_string(context(&run).join("spec.md")).unwrap(), "# Version two");
    engine.shutdown().await;
}

/// The lead freezes the card, as `wzdr card freeze` would.
fn freeze(store: &Store, card: CardId) {
    let freeze =
        NewFreeze { reason: "wait for me".into(), until_cards: Vec::new(), until_request: None };
    store.freeze_card(&Actor::Lead, card, &freeze, 6).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn t02_a_card_frozen_under_its_session_ends_frozen_and_its_thaw_resumes_it() {
    let rig = Rig::new();
    let card = rig.card();
    let up = rig.work(card).join("up");
    // A session that obeys: it ends its turn, and would end a second one after a nudge.
    rig.harness.then(
        card,
        format!(
            "started sess-f; echo kept > kept; git add kept; git commit -qm kept; echo up > {}; \
             read -r told; turn; read -r nudge; turn; hold",
            up.display()
        ),
    );
    rig.harness.then(card, "started sess-f; hold");
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    rig.read(&up).await;
    freeze(&rig.store, card);
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Stopped), Some(EndCause::Frozen)));
    assert!(!rig.kinds(card).contains(&"run.nudged".to_owned()));
    assert_eq!(rig.worktree(card).join("kept").metadata().unwrap().len(), 5);
    let repo = Repo::open(&rig.repo, "main").unwrap();
    assert_eq!(repo.ahead(card).unwrap(), Some(1), "the commit is gone");
    let why = plan(&engine.snapshot().unwrap()).why;
    assert!(matches!(why[&card], Why::Frozen { .. }), "{:?}", why[&card]);

    rig.store.unfreeze_card(&Actor::Lead, card, 7).unwrap();
    let again = rig.run(card, 1).await;
    let launch = wait("the second launch", || rig.harness.launched(again.id).pop()).await;
    engine.shutdown().await;
    assert_eq!(launch.resume.as_deref(), Some("sess-f"));
}

#[tokio::test(flavor = "multi_thread")]
async fn t04_a_session_that_works_on_under_a_freeze_and_hands_over_is_delivered() {
    let rig = Rig::new();
    let card = rig.card();
    let work = rig.work(card);
    rig.harness.then(
        card,
        format!(
            "started; echo up > {0}/up; read -r told; echo read > {0}/told; read go; turn; hold",
            work.display()
        ),
    );
    let engine = rig.start();

    let run = rig.run(card, 0).await;
    rig.read(&work.join("up")).await;
    freeze(&rig.store, card);
    rig.read(&work.join("told")).await;
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    let run = rig.ended(run.id).await;
    assert_eq!((run.outcome, run.cause), (Some(Outcome::Succeeded), Some(EndCause::Delivered)));
    engine.shutdown().await;
}

/// Where `FreezesThen` freezes the card.
#[derive(Clone, Copy, PartialEq)]
enum At {
    /// As the line that ends a turn is read: before the run's loop can look at the card.
    TurnEnd,
    /// Once the process is gone.
    Exit,
}

/// The script harness, with a freeze that lands at a chosen point of the run: what a race between
/// the freeze and the end of a session comes to, without the race.
struct FreezesThen {
    scripts: ScriptHarness,
    store: Arc<Store>,
    card: CardId,
    at: At,
}

impl Harness for FreezesThen {
    fn id(&self) -> &'static str {
        self.scripts.id()
    }
    fn probe(&self, host: &HostEnv) -> Probe {
        self.scripts.probe(host)
    }
    fn capabilities(&self) -> Capabilities {
        self.scripts.capabilities()
    }
    fn sandbox_needs(&self, host: &HostEnv) -> SandboxNeeds {
        self.scripts.sandbox_needs(host)
    }
    fn inject(&self, run: &RunContext) -> Result<(), HarnessError> {
        self.scripts.inject(run)
    }
    fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        self.scripts.launch(run, host)
    }
    fn encode_message(&self, text: &str) -> Vec<u8> {
        self.scripts.encode_message(text)
    }
    fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        let events = self.scripts.parse(line, state);
        let ended = events.iter().any(|e| matches!(e, SessionEvent::TurnEnded { .. }));
        if ended && self.at == At::TurnEnd {
            freeze(&self.store, self.card);
        }
        events
    }
    fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd {
        if self.at == At::Exit {
            freeze(&self.store, self.card);
        }
        self.scripts.end(state, exit)
    }
    fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        self.scripts.lead(lead, host)
    }
    fn login(&self, host: &HostEnv) -> Option<CommandSpec> {
        self.scripts.login(host)
    }
}

/// The end of a run of `script` whose card is frozen at `at`, and whether it was nudged.
async fn frozen_at(at: At, script: &str) -> (Option<Outcome>, Option<EndCause>, bool) {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, script);
    let harness = FreezesThen { scripts: rig.harness.clone(), store: rig.store.clone(), card, at };
    let config = EngineConfig {
        home: rig.home.clone(),
        config: Rig::config(),
        fake_harness: false,
        tick_ms: 100,
        version: "test",
    };
    let harnesses = HarnessSet::standard(false).with(Box::new(harness));
    let engine = Engine::start_with(rig.store.clone(), config, harnesses).unwrap();
    let run = rig.run(card, 0).await;
    let run = rig.ended(run.id).await;
    let nudged = rig.kinds(card).contains(&"run.nudged".to_owned());
    engine.shutdown().await;
    (run.outcome, run.cause, nudged)
}

/// Not one of the numbered.
#[tokio::test(flavor = "multi_thread")]
async fn a_freeze_the_session_was_not_told_of_is_looked_at_before_the_nudge() {
    let end = frozen_at(At::TurnEnd, "started; turn; hold").await;
    assert_eq!(end, (Some(Outcome::Stopped), Some(EndCause::Frozen), false));
}

/// Not one of the numbered.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_frozen_as_its_process_leaves_ends_frozen() {
    // Nudged already, its process leaves: without the freeze this is `no_delivery`.
    let end = frozen_at(At::Exit, "started; turn; read -r nudge; exit 0").await;
    assert_eq!(end, (Some(Outcome::Stopped), Some(EndCause::Frozen), true));
    // The same for a session a permission was refused to.
    let refused = r#"started; say '{"event":"blocked","tool":"Bash"}'; exit 0"#;
    let end = frozen_at(At::Exit, refused).await;
    assert_eq!(end, (Some(Outcome::Stopped), Some(EndCause::Frozen), false));
}
