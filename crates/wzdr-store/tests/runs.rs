//! The claim, the end of a run, and the return of a card by the merge queue.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection;
use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, CardId, EndCause, NewCard, NewFreeze, NewProject, Outcome, Role, RunKind, SandboxMode,
    Status, Usage, Verdict, VerifyFacts,
};
use wzdr_core::ports::HarnessInfo;
use wzdr_core::snapshot::Launch;
use wzdr_store::{Claimed, RunEnding, Store};

const USER: Actor = Actor::Human;

fn board() -> Store {
    let store = Store::open_in_memory(1).unwrap();
    let project = NewProject {
        slug: "demo".into(),
        name: "Demo".into(),
        repo: "/srv/demo".into(),
        main_branch: None,
        verify_cmd: None,
    };
    store.create_project(&USER, &project, 1).unwrap();
    store
}

fn card(store: &Store, status: Status) -> CardId {
    let new = NewCard {
        project: "demo".into(),
        title: "A card".into(),
        description: String::new(),
        status: Some(status),
        priority: None,
        assignee: Some("worker".into()),
        reviewer: None,
        parent_id: None,
        proposal: false,
    };
    store.create_card(&USER, &new, 2).unwrap().id
}

fn work(store: &Store, card: CardId, instance: u32) -> Launch {
    Launch {
        card,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(instance),
        harness: Some("claude-code".into()),
        entry_seq: store.card(card).unwrap().entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    }
}

fn merge(store: &Store, card: CardId) -> Claimed {
    let launch = Launch {
        kind: RunKind::Merge,
        role: None,
        instance: None,
        harness: None,
        ..work(store, card, 1)
    };
    store.claim_run(&launch, 4).unwrap()
}

fn ending(cause: EndCause) -> RunEnding {
    RunEnding {
        cause,
        note: Some("one line".into()),
        verify: None,
        reset_at: None,
        head_sha: Some("abc".into()),
        usage: Usage {
            input_tokens: 10,
            output_tokens: 20,
            cost_usd: Some(0.5),
            ..Usage::default()
        },
    }
}

fn kinds_since(store: &Store, after: i64) -> Vec<String> {
    store.events_after(after, 1000).unwrap().into_iter().map(|e| e.kind).collect()
}

#[test]
fn t11_a_claim_makes_the_run_moves_the_card_and_issues_its_token() {
    let store = board();
    let id = card(&store, Status::Todo);
    let before = store.last_event_id().unwrap();
    let claimed = store.claim_run(&work(&store, id, 1), 3).unwrap();

    assert_eq!(store.run(claimed.run.id).unwrap(), claimed.run);
    assert_eq!(claimed.card.status, Status::InProgress);
    assert_eq!(store.card(id).unwrap(), claimed.card);
    assert!(claimed.run.sandboxed);
    assert_eq!(kinds_since(&store, before), ["card.moved", "run.started"]);
    let moved = &store.events_after(before, 1).unwrap()[0];
    assert_eq!((moved.actor.as_str(), moved.run_id), ("worker-1", Some(claimed.run.id)));
    assert_eq!(moved.data["by_claim"], true);
    assert_eq!(
        store.actor_for(&claimed.token).unwrap(),
        Some(Actor::Agent {
            role: "worker".into(),
            instance: 1,
            run: claimed.run.id,
            card: id,
            kind: RunKind::Work,
            harness: "claude-code".into(),
        })
    );
}

#[test]
fn a_role_without_a_sandbox_is_claimed_and_journaled_as_such() {
    let store = board();
    let role = Role { sandbox: SandboxMode::Off, ..store.roles().unwrap().pop().unwrap() };
    assert_eq!(role.name, "worker");
    let harness = HarnessInfo {
        id: "claude-code".into(),
        available: true,
        version: None,
        detail: String::new(),
        reason: None,
        needs_network: true,
        suspension: None,
    };
    store.save_role(&USER, &role, &[harness], 2).unwrap();
    let id = card(&store, Status::Todo);
    let before = store.last_event_id().unwrap();

    let claimed = store.claim_run(&work(&store, id, 1), 3).unwrap();
    assert!(!claimed.run.sandboxed);
    assert_eq!(kinds_since(&store, before), ["card.moved", "run.started", "run.unsandboxed"]);
}

#[test]
fn a_claim_that_names_what_does_not_exist_is_refused() {
    let store = board();
    let id = card(&store, Status::InProgress);
    let before = store.last_event_id().unwrap();
    let unknown = Launch { role: Some("nobody".into()), ..work(&store, id, 1) };
    assert!(matches!(store.claim_run(&unknown, 3), Err(Error::Conflict(_))));
    let nameless = Launch { instance: None, ..work(&store, id, 1) };
    assert!(matches!(store.claim_run(&nameless, 3), Err(Error::Invalid(_))));
    assert_eq!(store.last_event_id().unwrap(), before);

    // A card already in progress is not moved again.
    store.claim_run(&work(&store, id, 1), 3).unwrap();
    assert_eq!(kinds_since(&store, before), ["run.started"]);
}

#[test]
fn t12_one_run_for_a_card_and_one_for_an_instance() {
    let store = board();
    let (first, second) = (card(&store, Status::Todo), card(&store, Status::Todo));
    store.claim_run(&work(&store, first, 1), 3).unwrap();
    let before = store.last_event_id().unwrap();

    // The same card, another instance.
    let again = store.claim_run(&work(&store, first, 2), 3);
    assert!(matches!(again, Err(Error::Conflict(_))), "{again:?}");
    // Another card, the same instance.
    let busy = store.claim_run(&work(&store, second, 1), 3);
    assert!(matches!(busy, Err(Error::Conflict(_))), "{busy:?}");
    // An instance the role does not have.
    let beyond = store.claim_run(&work(&store, second, 3), 3);
    assert!(matches!(beyond, Err(Error::Conflict(_))), "{beyond:?}");
    assert_eq!(store.last_event_id().unwrap(), before);
    assert_eq!(store.card(second).unwrap().status, Status::Todo);

    store.claim_run(&work(&store, second, 2), 3).unwrap();
}

#[test]
fn t13_a_card_that_does_not_ask_is_not_claimed() {
    let store = board();
    let frozen = card(&store, Status::Todo);
    let freeze = NewFreeze { reason: "waits".into(), until_cards: Vec::new(), until_request: None };
    store.freeze_card(&USER, frozen, &freeze, 2).unwrap();
    let archived = card(&store, Status::Todo);
    store.archive_card(&USER, archived, 2).unwrap();
    let elsewhere = card(&store, Status::Backlog);
    let before = store.last_event_id().unwrap();

    for id in [frozen, archived, elsewhere] {
        let refused = store.claim_run(&work(&store, id, 1), 3);
        assert!(matches!(refused, Err(Error::Conflict(_))), "card {id}: {refused:?}");
        assert_eq!(store.runs(Some(id), false).unwrap(), []);
    }
    assert_eq!(store.last_event_id().unwrap(), before);
}

#[test]
fn t14_the_end_revokes_the_token_and_happens_once() {
    let store = board();
    let id = card(&store, Status::Todo);
    let claimed = store.claim_run(&work(&store, id, 1), 3).unwrap();
    store.set_run_session(claimed.run.id, "s-1", 4).unwrap();
    let card_before = store.card(id).unwrap();

    let ended = store.end_run(claimed.run.id, &ending(EndCause::HarnessError), 5).unwrap();
    assert_eq!(
        (ended.ended_at, ended.outcome, ended.cause),
        (Some(5), Some(Outcome::Failed), Some(EndCause::HarnessError))
    );
    assert_eq!((ended.session.as_deref(), ended.head_sha.as_deref()), (Some("s-1"), Some("abc")));
    assert_eq!(ended.usage, ending(EndCause::HarnessError).usage);
    assert_eq!(store.actor_for(&claimed.token).unwrap(), None);
    assert_eq!(store.card(id).unwrap(), card_before, "the end moves the run alone");
    assert_eq!(store.runs(None, true).unwrap(), []);

    let before = store.last_event_id().unwrap();
    let again = store.end_run(claimed.run.id, &ending(EndCause::ByHuman), 9).unwrap();
    assert_eq!(again, ended);
    assert_eq!(store.last_event_id().unwrap(), before);
}

#[test]
fn t15_a_returned_card_goes_back_to_its_author_with_the_cause() {
    let store = board();
    let id = card(&store, Status::Review);
    store.review_card(&USER, id, Verdict::Approve, None, Some("abc"), 3).unwrap();
    store.move_card(&USER, id, Status::Done, None, Some("abc"), 3).unwrap();
    let validated = store.card(id).unwrap();
    let claimed = merge(&store, id);
    assert_eq!(claimed.token, "", "a merge has no agent");
    assert_eq!(store.actor_for("").unwrap(), None);
    let before = store.last_event_id().unwrap();

    let note = "CONFLICT in a.txt";
    let card = store.return_card(claimed.run.id, id, EndCause::RebaseConflict, note, 5).unwrap();
    assert_eq!(card.status, Status::InProgress);
    assert_eq!(
        (card.validated_by, card.validated_at, card.validated_sha, card.review_state),
        (None, None, None, None)
    );
    assert_eq!(card.returned_cause, Some(EndCause::RebaseConflict));
    assert_eq!((card.rework_rounds, card.entry_seq), (1, validated.entry_seq + 1));
    let comment = store.comments(id).unwrap().pop().unwrap();
    assert_eq!(comment.author, "system");
    // The note is the facts alone; the comment says the cause's sentence once, then the facts.
    assert_eq!(
        comment.body,
        "The merge failed: the branch conflicts with the main branch.\n\n```\nCONFLICT in a.txt\n```"
    );
    assert_eq!(comment.run_id, Some(claimed.run.id));
    assert_eq!(kinds_since(&store, before), ["card.returned"]);

    store.end_run(claimed.run.id, &ending(EndCause::RebaseConflict), 6).unwrap();
    store.move_card(&USER, id, Status::Done, None, Some("def"), 7).unwrap();
    assert_eq!(store.card(id).unwrap().returned_cause, None, "a validation closes the return");
}

#[test]
fn a_card_handed_over_again_drops_its_returned_label() {
    let store = board();
    let id = card(&store, Status::Review);
    store.review_card(&USER, id, Verdict::Approve, None, Some("abc"), 3).unwrap();
    store.move_card(&USER, id, Status::Done, None, Some("abc"), 3).unwrap();
    let claimed = merge(&store, id);
    let returned =
        store.return_card(claimed.run.id, id, EndCause::RebaseConflict, "a.txt", 5).unwrap();
    assert_eq!(returned.status, Status::InProgress);
    assert_eq!(returned.returned_cause, Some(EndCause::RebaseConflict));

    // The author reworked the branch and hands the card over again: the return is no longer
    // the latest truth of the card, and the tile shows the latest truth alone.
    let handed = store.move_card(&USER, id, Status::Review, None, None, 6).unwrap();
    assert_eq!(handed.status, Status::Review);
    assert_eq!(handed.returned_cause, None, "a new hand-over closes the return");
    assert_eq!(handed.entry_seq, returned.entry_seq + 1);
}

#[test]
fn a_failed_check_says_its_command_its_code_and_its_output_to_the_author() {
    let store = board();
    let id = card(&store, Status::Review);
    store.review_card(&USER, id, Verdict::Approve, None, Some("abc"), 3).unwrap();
    store.move_card(&USER, id, Status::Done, None, Some("abc"), 3).unwrap();
    let claimed = merge(&store, id);
    // The note is what the merge wrote: the facts as lines, with the end of the output or the
    // words that say it said nothing.
    let note = "command: make check\nexit: 1\noutput:\n(no output)";
    let returned = store.return_card(claimed.run.id, id, EndCause::VerifyFailed, note, 5).unwrap();
    assert_eq!(returned.returned_cause, Some(EndCause::VerifyFailed));

    let comment = store.comments(id).unwrap().pop().unwrap();
    assert_eq!(
        comment.body,
        "The merge failed: the project's check failed.\n\n```\ncommand: make check\nexit: 1\noutput:\n(no output)\n```",
        "the sentence once, then the facts as a code block"
    );
    assert!(!comment.body.contains(".:"), "nothing ends a sentence twice over");
}

/// The output of a check is not Markdown: a line of dashes made a title of the command, and a fence
/// inside the output must not close the block that holds it.
#[test]
fn the_facts_of_a_failed_merge_stay_a_code_block_whatever_they_hold() {
    for (output, fence) in [
        (".....\n----------\nRan 5 tests", "```"),
        ("```\nnot the end\n```", "````"),
        ("a ```` b", "`````"),
    ] {
        let store = board();
        let id = card(&store, Status::Review);
        store.move_card(&USER, id, Status::Done, None, Some("abc"), 3).unwrap();
        let claimed = merge(&store, id);
        let note = format!("command: make check\nexit: 1\noutput:\n{output}");
        store.return_card(claimed.run.id, id, EndCause::VerifyFailed, &note, 5).unwrap();

        let body = store.comments(id).unwrap().pop().unwrap().body;
        assert_eq!(
            body,
            format!("The merge failed: the project's check failed.\n\n{fence}\n{note}\n{fence}")
        );
    }
}

#[test]
fn a_run_keeps_the_facts_of_the_check_that_failed_it() {
    let store = board();
    let id = card(&store, Status::Todo);
    let worker = store.claim_run(&work(&store, id, 1), 3).unwrap();
    let facts = VerifyFacts {
        command: "make check".into(),
        exit_code: Some(1),
        output: "make: *** [check] Error 1".into(),
    };
    let note = "command: make check\nexit: 1\noutput:\nmake: *** [check] Error 1".to_owned();
    let ending = RunEnding {
        cause: EndCause::VerifyFailed,
        note: Some(note.clone()),
        verify: Some(facts.clone()),
        reset_at: None,
        head_sha: None,
        usage: Usage::default(),
    };

    let ended = store.end_run(worker.run.id, &ending, 4).unwrap();
    assert_eq!(ended.note.as_deref(), Some(note.as_str()));
    assert_eq!(ended.verify, Some(facts.clone()), "the page reads the facts as data");

    // The facts stay after the row is read again, out of the column they are kept in.
    assert_eq!(store.run(worker.run.id).unwrap().verify, Some(facts));
}

#[test]
fn the_queue_acts_on_a_card_from_its_merge_run_only() {
    let store = board();
    let id = card(&store, Status::Todo);
    let worker = store.claim_run(&work(&store, id, 1), 3).unwrap();
    let before = store.last_event_id().unwrap();

    let merged = store.mark_merged(worker.run.id, id, "abc", &[], 4);
    assert!(matches!(merged, Err(Error::Conflict(_))), "{merged:?}");
    let returned = store.return_card(worker.run.id, id, EndCause::VerifyFailed, "", 4);
    assert!(matches!(returned, Err(Error::Conflict(_))), "{returned:?}");
    assert_eq!(store.last_event_id().unwrap(), before);

    // The merge run of another card.
    let (a, b) = (card(&store, Status::Review), card(&store, Status::Review));
    for id in [a, b] {
        store.move_card(&USER, id, Status::Done, None, Some("abc"), 4).unwrap();
    }
    let merging_a = merge(&store, a);
    let crossed = store.mark_merged(merging_a.run.id, b, "abc", &[], 5);
    assert!(matches!(crossed, Err(Error::Conflict(_))), "{crossed:?}");
}

#[test]
fn the_replay_of_a_merge_s_last_step_changes_nothing() {
    let store = board();
    let id = card(&store, Status::Review);
    store.move_card(&USER, id, Status::Done, None, Some("abc"), 3).unwrap();
    let claimed = merge(&store, id);
    let first = store.mark_merged(claimed.run.id, id, "abc", &[], 5).unwrap();
    let before = store.last_event_id().unwrap();
    assert_eq!(store.mark_merged(claimed.run.id, id, "abc", &[], 6).unwrap(), first);
    assert_eq!(store.last_event_id().unwrap(), before);
}

#[test]
fn a_merged_card_that_was_reopened_is_merged_a_second_time() {
    let store = board();
    let id = card(&store, Status::Review);
    store.move_card(&USER, id, Status::Done, None, Some("abc"), 3).unwrap();
    let first = merge(&store, id).run.id;
    store.mark_merged(first, id, "abc", &[], 5).unwrap();
    store.end_run(first, &ending(EndCause::Merged), 5).unwrap();

    let reopened = store.move_card(&USER, id, Status::Todo, None, None, 6).unwrap();
    assert_eq!((reopened.merged_sha, reopened.merged_at), (None, None));

    store.move_card(&USER, id, Status::Done, None, Some("def"), 7).unwrap();
    let second = merge(&store, id).run.id;
    let before = store.last_event_id().unwrap();
    let merged = store.mark_merged(second, id, "def", &[], 8).unwrap();
    assert_eq!((merged.merged_sha.as_deref(), merged.merged_at), (Some("def"), Some(8)));
    assert_eq!(kinds_since(&store, before), ["card.merged"]);
}

#[test]
fn a_kept_worktree_is_said_once_for_each_merge() {
    let store = board();
    let id = card(&store, Status::Review);
    for sha in ["abc", "def"] {
        store.move_card(&USER, id, Status::Done, None, Some(sha), 3).unwrap();
        let run = merge(&store, id).run.id;
        store.mark_merged(run, id, sha, &[], 5).unwrap();
        let before = store.last_event_id().unwrap();
        store.keep_worktree(run, id, 6).unwrap();
        store.keep_worktree(run, id, 7).unwrap();
        assert_eq!(kinds_since(&store, before), ["card.worktree_kept"], "{sha}");
        store.end_run(run, &ending(EndCause::Merged), 8).unwrap();
        store.move_card(&USER, id, Status::Todo, None, None, 9).unwrap();
    }
    let said = store.comments(id).unwrap();
    assert_eq!(said.iter().filter(|c| c.author == "system").count(), 2);
}

#[test]
fn a_card_reopened_while_it_was_merging_is_not_marked_merged() {
    let store = board();
    let id = card(&store, Status::Review);
    store.move_card(&USER, id, Status::Done, None, Some("abc"), 3).unwrap();
    let first = merge(&store, id).run.id;
    store.move_card(&USER, id, Status::Todo, None, None, 5).unwrap();
    // Validated again before the first merge is over: it merged the commit of before.
    store.move_card(&USER, id, Status::Done, None, Some("def"), 5).unwrap();

    let before = store.last_event_id().unwrap();
    let card = store.mark_merged(first, id, "abc", &[], 6).unwrap();
    assert_eq!((card.merged_sha, card.merged_at), (None, None));
    assert_eq!(kinds_since(&store, before), ["card.merged"]);
    store.mark_merged(first, id, "abc", &[], 7).unwrap();
    assert_eq!(kinds_since(&store, before), ["card.merged"], "the replay changes nothing");

    store.end_run(first, &ending(EndCause::Merged), 7).unwrap();
    merge(&store, id);
}

#[test]
fn t03_an_archived_worktree_is_said_once_for_each_archiving() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("wzdr.db");
    let store = Store::open(&path, &home.path().join("backups"), 1).unwrap();
    let project = NewProject {
        slug: "demo".into(),
        name: "Demo".into(),
        repo: "/srv/demo".into(),
        main_branch: None,
        verify_cmd: None,
    };
    store.create_project(&USER, &project, 1).unwrap();
    let id = card(&store, Status::Todo);
    let before = store.last_event_id().unwrap();
    store.archive_card(&USER, id, 3).unwrap();
    store.keep_archived_worktree(id, 4).unwrap();
    store.keep_archived_worktree(id, 5).unwrap();
    assert_eq!(kinds_since(&store, before), ["card.archived", "card.worktree_kept"]);
    let kept = store.events_after(before, 10).unwrap().pop().unwrap();
    assert_eq!(kept.data["archived"], true);
    let said = store.comments(id).unwrap();
    assert_eq!(said.iter().filter(|c| c.author == "system").count(), 1);

    // The card comes back to life — a restored database, by hand — and is archived again.
    Connection::open(&path)
        .unwrap()
        .execute("UPDATE cards SET archived_at = NULL WHERE id = ?1", [id])
        .unwrap();
    store.archive_card(&USER, id, 6).unwrap();
    let before = store.last_event_id().unwrap();
    store.keep_archived_worktree(id, 7).unwrap();
    store.keep_archived_worktree(id, 8).unwrap();
    assert_eq!(kinds_since(&store, before), ["card.worktree_kept"]);
    let said = store.comments(id).unwrap();
    assert_eq!(said.iter().filter(|c| c.author == "system").count(), 2);
}
