#![allow(clippy::unwrap_used, clippy::expect_used)]
//! What a page reads of a run and of its card: what it is doing, its thread, what it changed.

mod support;

use support::{Rig, git, send, wait};
use wzdr_core::changes::{CardChanges, ChangeKind, ChangeSet, FileLines};
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, CardId, Status};
use wzdr_core::ports::EnginePort;
use wzdr_core::transcript::{Action, Answered, Doing, Entry, Purpose};
use wzdr_engine::EngineHandle;

/// The set of a card's changes, and whether they are on the main branch.
fn set(changes: CardChanges) -> (ChangeSet, bool) {
    match changes {
        CardChanges::Branch(set) => (set, false),
        CardChanges::Merged { last_only: false, set } => (set, true),
        other => panic!("{other:?}"),
    }
}

/// An agent that writes `cart.py` in its worktree, commits it, and waits for a word at each step.
fn script() -> String {
    r#"started
say '{"event":"says","text":"I round the **total**."}'
say "{\"event\":\"edits\",\"id\":\"1\",\"path\":\"$PWD/cart.py\"}"
read -r _
printf '<script>alert(1)</script>\n' > cart.py
git add cart.py && git commit -qm 'Round <b>it</b>'
say '{"event":"answers","id":"1","output":"written"}'
say '{"event":"runs","id":"2","command":"python3 test_cart.py"}'
read -r _
say '{"event":"answers","id":"2","output":"FAILED (failures=1)","ok":false}'
echo 'Traceback: a line of the program' >&2
read -r _
turn; hold"#
        .to_owned()
}

async fn does(engine: &EngineHandle, card: CardId, wanted: impl Fn(&Doing) -> bool) -> Doing {
    wait("the run's activity", || {
        let activity = engine.activity();
        activity.into_iter().find(|a| a.card == card && wanted(&a.doing)).map(|a| {
            assert!(a.since > 0);
            a.doing
        })
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_read_while_it_works_and_after() {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, script());
    let engine = rig.start();
    let run = rig.run(card, 0).await;

    // While it works: the file it writes, told from its worktree, then the tests it runs.
    let edits = Doing::Does { action: Action::Edits { path: "cart.py".into() } };
    does(&engine, card, |doing| *doing == edits).await;
    send(&engine, run.id, "go").await;
    let tests = |doing: &Doing| {
        matches!(doing, Doing::Does { action: Action::Runs { purpose: Some(Purpose::Tests), .. } })
    };
    does(&engine, card, tests).await;
    let told = engine.run_transcript(run.id).unwrap();
    assert!(matches!(told.entries.last(), Some(Entry::Did { answered: Answered::NotYet, .. })));
    // Its branch is read before it is delivered.
    let (now, landed) = set(engine.card_changes(card).unwrap());
    assert_eq!((now.file_count, landed), (1, false));

    send(&engine, run.id, "go").await;
    does(&engine, card, |doing| *doing == Doing::Thinks).await;
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    rig.ended(run.id).await;
    wait("the run to leave", || engine.activity().is_empty().then_some(())).await;

    let told = engine.run_transcript(run.id).unwrap();
    assert_eq!(told.touched, ["cart.py"]);
    let did = |action, answered, output: &str| Entry::Did {
        action,
        answered,
        output: output.into(),
        cut: 0,
    };
    assert_eq!(
        told.entries,
        [
            Entry::Said { text: "I round the **total**.".into() },
            did(Action::Edits { path: "cart.py".into() }, Answered::Ok, "written"),
            did(
                Action::runs("python3 test_cart.py", None),
                Answered::Failed,
                "FAILED (failures=1)"
            ),
            Entry::Printed { text: "Traceback: a line of the program".into(), cut: 0 },
        ]
    );
    assert!(matches!(engine.run_transcript(99), Err(Error::NotFound(_))));
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_card_changes_is_read_before_its_merge_after_it_and_without_its_branch() {
    if !support::sandbox() {
        return;
    }
    let rig = Rig::new();
    let engine = rig.start();
    let idle = rig.card_in(Status::Backlog, "user");
    assert_eq!(engine.card_changes(idle).unwrap(), CardChanges::None);

    let card = rig.card_in(Status::Backlog, "user");
    rig.harness.then(card, script());
    rig.store.move_card(&Actor::Human, card, Status::Todo, None, None, 5).unwrap();
    engine.poke();
    let run = rig.run(card, 0).await;
    for _ in 0..2 {
        send(&engine, run.id, "go").await;
    }
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    rig.ended(run.id).await;

    let read = |landed: bool| {
        let (set, on_main) = set(engine.card_changes(card).unwrap());
        assert_eq!(on_main, landed);
        assert_eq!(set.commits.len(), 1);
        assert_eq!(set.commits[0].subject, "Round <b>it</b>");
        assert!(set.commits[0].at > 1_600_000_000_000, "milliseconds");
        assert_eq!((set.files[0].path.as_str(), set.files[0].kind), ("cart.py", ChangeKind::Added));
        assert_eq!((set.files[0].added, set.files[0].removed), (Some(1), Some(0)));
        let FileLines::Lines { hunks, cut } =
            engine.card_file_lines(card, "cart.py", None).unwrap()
        else {
            panic!("no line")
        };
        assert!(!cut);
        assert_eq!(hunks[0].lines, ["+<script>alert(1)</script>"]);
    };
    read(false);
    assert_eq!(engine.card_file_lines(card, "README.md", None).unwrap(), FileLines::Absent);
    for odd in ["", "a\0b"] {
        assert!(matches!(engine.card_file_lines(card, odd, None), Err(Error::Invalid(_))));
    }

    // The branch goes with the merge, and what it brought is read all the same — even once another
    // card moved the main branch.
    let tip = engine.branch_tip(card).unwrap();
    rig.store.move_card(&Actor::Human, card, Status::Done, None, tip.as_deref(), 6).unwrap();
    engine.poke();
    wait("the merge", || rig.load(card).merged_sha).await;
    wait("the branch to go", || engine.branch_tip(card).unwrap().is_none().then_some(())).await;
    std::fs::write(rig.repo.join("later.txt"), "later\n").unwrap();
    git(&rig.repo, &["add", "later.txt"]);
    git(&rig.repo, &["commit", "-qm", "later"]);
    read(true);

    // Reopened: nothing of its own until its next run.
    rig.store.move_card(&Actor::Human, card, Status::Backlog, None, None, 9).unwrap();
    assert_eq!(engine.card_changes(card).unwrap(), CardChanges::None);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_branch_or_a_repository_gone_is_said_and_refuses_nothing() {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, "started; turn; turn");
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    rig.ended(run.id).await;
    engine.shutdown().await;

    let (set, _) = set(engine.card_changes(card).unwrap());
    assert_eq!((set.commit_count, set.file_count), (0, 0));
    git(&rig.repo, &["worktree", "remove", "--force", rig.worktree(card).to_str().unwrap()]);
    git(&rig.repo, &["branch", "-D", &format!("card/{card}")]);
    let gone = CardChanges::Gone { branch: format!("card/{card}") };
    assert_eq!(engine.card_changes(card).unwrap(), gone);
    assert_eq!(engine.card_file_lines(card, "README.md", None).unwrap(), FileLines::Absent);

    std::fs::rename(&rig.repo, rig.root.join("moved")).unwrap();
    assert!(
        matches!(engine.card_changes(card).unwrap(), CardChanges::Unreadable { detail } if !detail.is_empty())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_merge_recorded_without_its_start_tells_its_last_commit() {
    let rig = Rig::new();
    let card = rig.card_in(Status::Backlog, "user");
    for name in ["one", "two"] {
        std::fs::write(rig.repo.join(name), "x\n").unwrap();
        git(&rig.repo, &["add", name]);
        git(&rig.repo, &["commit", "-qm", name]);
    }
    let sha = git(&rig.repo, &["rev-parse", "main"]);
    let engine = rig.start();
    let tip = Some(sha.as_str());
    let claimed = support::merging(&rig, card, tip);
    rig.store.mark_merged(claimed, card, &sha, &[], 9).unwrap();
    let CardChanges::Merged { last_only, set } = engine.card_changes(card).unwrap() else {
        panic!("not merged")
    };
    assert!(last_only);
    assert_eq!((set.commits.len(), set.commits[0].subject.as_str()), (1, "two"));

    // A merge with nothing of the card's own.
    let empty = rig.card_in(Status::Backlog, "user");
    let claimed = support::merging(&rig, empty, None);
    rig.store.mark_merged(claimed, empty, "", &[], 9).unwrap();
    assert_eq!(engine.card_changes(empty).unwrap(), CardChanges::Nothing);
    engine.shutdown().await;
}
