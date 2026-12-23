//! What the lead is told (plan §11.3).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wzdr_core::lead::{digest, notices};
use wzdr_core::model::{Card, EndCause, Event, Priority, ReviewState, Settings, Status};
use wzdr_core::notice::{Notice, NoticeKind};
use wzdr_core::snapshot::Why;

const NOW: i64 = 1_800_000_000_000;

fn event(id: i64, actor: &str, kind: &str, data: Value) -> Event {
    Event {
        id,
        at: NOW,
        actor: actor.into(),
        run_id: None,
        kind: kind.into(),
        project_id: Some(1),
        card_id: Some(1),
        data,
    }
}

fn ended(id: i64, run: i64, kind: &str, cause: EndCause) -> Event {
    let outcome = serde_json::to_value(cause.outcome()).unwrap();
    let data = json!({"run": run, "kind": kind, "outcome": outcome, "cause": cause,
        "note": null, "reset_at": null});
    event(id, "system", "run.ended", data)
}

fn card(status: Status) -> Card {
    Card {
        pull_request: None,
        id: 1,
        project_id: 1,
        parent_id: None,
        title: "a card".into(),
        description: String::new(),
        status,
        position: 1.0,
        priority: Priority::Medium,
        assignee: Some("worker".into()),
        reviewer: None,
        review_state: None,
        reviewed_by: None,
        reviewed_harness: None,
        approved_sha: None,
        validated_by: None,
        validated_at: None,
        validated_sha: None,
        delegated: false,
        returned_cause: None,
        frozen: None,
        proposal: None,
        gesture_for: None,
        entry_seq: 1,
        entered_at: NOW,
        rework_rounds: 0,
        merged_sha: None,
        merged_at: None,
        created_by: "user".into(),
        created_at: NOW,
        updated_at: NOW,
        archived_at: None,
        repo: None,
    }
}

fn told(events: &[Event], cards: &[Card], why: &[(i64, Why)]) -> Vec<Notice> {
    let why: BTreeMap<i64, Why> = why.iter().cloned().collect();
    notices(events, cards, &why, &BTreeMap::new(), &Settings::default())
}

fn kinds(notices: &[Notice]) -> Vec<NoticeKind> {
    notices.iter().map(|n| n.kind).collect()
}

fn suspended(cause: EndCause) -> Why {
    Why::HarnessSuspended {
        harness: "claude".into(),
        cause,
        since: NOW,
        next_trial_at: NOW + 600_000,
    }
}

fn spent(run: i64, cause: EndCause) -> Why {
    Why::AlreadyRan { run, cause }
}

#[test]
fn t19_one_case_for_each_row_of_the_table() {
    use NoticeKind::*;
    let one = |e: Event, cards: &[Card], why: &[(i64, Why)], kind: NoticeKind| {
        let got = told(&[e], cards, why);
        assert_eq!(kinds(&got), vec![kind]);
        assert_eq!(got[0].event, 7);
        assert!(!got[0].text.is_empty() && !got[0].text.contains('\n'), "{}", got[0].text);
        got[0].clone()
    };

    let got = one(ended(7, 3, "work", EndCause::NoDelivery), &[], &[], RunFailed);
    assert_eq!((got.card, got.run), (Some(1), Some(3)));
    // A machine failure, once the retry is spent.
    let why = [(1, spent(3, EndCause::Timeout))];
    one(ended(7, 3, "work", EndCause::Timeout), &[], &why, RunFailed);
    let why = [(1, spent(3, EndCause::MainMoved))];
    one(ended(7, 3, "merge", EndCause::MainMoved), &[], &why, MergeStuck);

    let mut capped = card(Status::InProgress);
    capped.rework_rounds = 3;
    let changes = json!({"verdict": "changes", "sha": "abc", "harness": "claude"});
    one(event(7, "qc-1", "card.reviewed", changes.clone()), &[capped], &[], ReworkCap);
    let mut tried = card(Status::InProgress);
    tried.rework_rounds = 2;
    assert_eq!(told(&[event(7, "qc-1", "card.reviewed", changes)], &[tried], &[]), []);

    let mut approved = card(Status::Review);
    approved.review_state = Some(ReviewState::Approved);
    // An approval nobody signed, or signed with no harness, is not independent.
    approved.reviewed_by = Some("qc-1".into());
    approved.reviewed_harness = Some("claude".into());
    let approve = json!({"verdict": "approve", "sha": "abc", "harness": "claude"});
    let verdict = event(7, "qc-1", "card.reviewed", approve);
    one(verdict.clone(), std::slice::from_ref(&approved), &[], AwaitingValidation);
    let off = Settings { delegation: false, ..Settings::default() };
    assert_eq!(
        notices(
            std::slice::from_ref(&verdict),
            &[approved],
            &BTreeMap::new(),
            &BTreeMap::new(),
            &off
        ),
        []
    );
    // Validated since: nothing left to do.
    assert_eq!(told(&[verdict], &[card(Status::Done)], &[]), []);

    let returned = json!({"cause": "verify_failed", "run": 3});
    let got = one(event(7, "system", "card.returned", returned), &[], &[], MergeReturned);
    assert!(got.text.contains("check failed"), "{}", got.text);
    let kept = event(7, "system", "card.worktree_kept", json!({"run": 3}));
    let got = one(kept, &[], &[], WorktreeKept);
    assert_eq!((got.card, got.run), (Some(1), Some(3)));
    let failed = event(7, "system", "card.cleanup_failed", json!({"error": "e"}));
    let got = one(failed, &[], &[], WorktreeKept);
    assert!(got.text.starts_with("its clean-up failed"), "{}", got.text);

    // The merge's own defect is told by the return alone.
    assert_eq!(told(&[ended(7, 3, "merge", EndCause::VerifyFailed)], &[], &[]), []);

    let asked = json!({"id": 4, "kind": "decision", "text": "which\none?"});
    let got = one(event(7, "worker-1", "request.asked", asked), &[], &[], RequestAsked);
    assert!(got.text.contains("which one?"), "{}", got.text);
    let answered = json!({"id": 4, "answer": {"options": [0], "text": null}});
    one(event(7, "user", "request.answered", answered), &[], &[], RequestAnswered);

    let proposed = json!({"title": "t", "status": "backlog", "proposal": true});
    one(event(7, "worker-1", "card.created", proposed), &[], &[], Proposal);

    let moved = json!({"from": "in_progress", "to": "review", "by_claim": false});
    let review = event(7, "worker-1", "card.moved", moved);
    one(review.clone(), &[], &[(1, Why::NoReviewer)], NoReviewer);
    let dependent = Why::NoIndependentReviewer { author_harness: "claude".into() };
    one(review.clone(), &[], &[(1, dependent)], NoReviewer);

    one(
        ended(7, 3, "work", EndCause::HarnessAuth),
        &[],
        &[(1, suspended(EndCause::HarnessAuth))],
        HarnessSuspended,
    );
    // Three errors in a row suspend; one does not.
    let error = ended(7, 3, "work", EndCause::HarnessError);
    let got = one(error.clone(), &[], &[(1, suspended(EndCause::HarnessError))], HarnessSuspended);
    assert!(got.text.contains("`claude`") && got.text.contains("next trial"), "{}", got.text);
    assert_eq!(told(&[error], &[], &[]), []);

    let no_sandbox = Why::SandboxUnavailable { detail: "no bwrap".into() };
    for (kind, data) in [
        ("card.moved", json!({"from": "backlog", "to": "todo", "by_claim": false})),
        ("card.moved", json!({"from": "in_progress", "to": "review", "by_claim": false})),
        ("card.created", json!({"title": "t", "status": "todo", "proposal": false})),
        ("card.reopened", json!({"to": "todo", "was_validated_by": "user"})),
        ("card.validated", json!({"from": "review", "sha": "abc", "delegated": false})),
    ] {
        let why = [(1, no_sandbox.clone())];
        one(event(7, "user", kind, data), &[], &why, SandboxUnavailable);
    }
    // A card held for another reason, or not asking for a run, says nothing.
    assert_eq!(told(&[review], &[], &[(1, Why::Paused)]), []);

    let unsandboxed = json!({"run": 3, "role": "worker"});
    let got = one(event(7, "worker-1", "run.unsandboxed", unsandboxed), &[], &[], RunUnsandboxed);
    assert_eq!(got.run, Some(3));

    let mut synced = event(
        7,
        "system",
        "skills.synced",
        json!({"written": [], "replaced": [],
        "kept": ["review"]}),
    );
    synced.card_id = None;
    let got = one(synced.clone(), &[], &[], SkillKept);
    assert!(got.card.is_none() && got.text.contains("review"), "{}", got.text);
    synced.data = json!({"written": [], "replaced": ["review"], "kept": []});
    assert_eq!(told(&[synced], &[], &[]), []);
}

#[test]
fn t20_what_gives_no_notice_or_only_one() {
    let asked = json!({"id": 4, "kind": "decision", "text": "?"});
    assert_eq!(told(&[event(1, "lead", "request.asked", asked)], &[], &[]), []);

    let mut second = ended(2, 4, "work", EndCause::HarnessLimit);
    second.card_id = Some(2);
    let both = [ended(1, 3, "work", EndCause::HarnessLimit), second];
    let why = [(1, suspended(EndCause::HarnessLimit)), (2, suspended(EndCause::HarnessLimit))];
    assert_eq!(kinds(&told(&both, &[], &why)), vec![NoticeKind::HarnessSuspended]);
    // The card of one loss is the trial, and names no harness any more.
    let why = [(2, suspended(EndCause::HarnessLimit))];
    assert_eq!(kinds(&told(&both, &[], &why)), vec![NoticeKind::HarnessSuspended]);
    assert_eq!(kinds(&told(&both, &[], &[])), vec![NoticeKind::HarnessSuspended]);

    // Credentials then limit: the older loss matches no card's reason, and is not a second notice.
    let mut first = ended(1, 3, "work", EndCause::HarnessAuth);
    first.card_id = Some(2);
    let both = [first, ended(2, 4, "work", EndCause::HarnessLimit)];
    let why = [(1, suspended(EndCause::HarnessLimit))];
    let got = told(&both, &[], &why);
    assert_eq!(got.iter().map(|n| n.run).collect::<Vec<_>>(), [Some(4)]);

    let failed = ended(1, 3, "work", EndCause::Timeout);
    let retried = Why::RetryScheduled { at: NOW + 30_000, after: EndCause::Timeout };
    assert_eq!(told(std::slice::from_ref(&failed), &[], &[(1, retried)]), []);
    // Two failures in the batch: the one that spent the retry is told.
    let both = [failed, ended(2, 5, "work", EndCause::Timeout)];
    let got = told(&both, &[], &[(1, spent(5, EndCause::Timeout))]);
    assert_eq!(got.iter().map(|n| n.run).collect::<Vec<_>>(), [Some(5)]);
}

#[test]
fn t21_the_digest() {
    assert_eq!(digest(&[]), "");
    let mut asked = event(1, "worker-1", "request.asked", json!({"id": 4, "text": "a\nb"}));
    asked.card_id = Some(12);
    let failed = ended(2, 3, "work", EndCause::NoDelivery);
    let text = digest(&told(&[asked, failed], &[], &[]));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].contains("card 12") && lines[1].contains("card 1:"), "{text}");
    assert!(lines[2].contains("`wzdr wait` running"), "{text}");
}

#[test]
fn t23_a_validation_without_a_sandbox() {
    let validated = |actor: &str| {
        let data = json!({"from": "review", "sha": "abc", "delegated": actor == "lead"});
        let why = [(1, Why::SandboxUnavailable { detail: "no bwrap".into() })];
        told(&[event(1, actor, "card.validated", data)], &[card(Status::Done)], &why)
    };
    assert_eq!(kinds(&validated("user")), vec![NoticeKind::SandboxUnavailable]);
    assert_eq!(validated("lead"), []);
}

#[test]
fn a_blocked_run_is_told_with_its_note_on_one_cut_line() {
    let blocked = |note: &str| {
        let mut e = ended(7, 3, "work", EndCause::Blocked);
        e.data["note"] = json!(note);
        let got = told(&[e], &[], &[(1, spent(3, EndCause::Blocked))]);
        assert_eq!(kinds(&got), [NoticeKind::RunFailed]);
        got[0].text.clone()
    };
    let text = blocked("permission refused: Edit, Bash — write to\nhello.txt");
    assert!(
        text.starts_with("run 3 blocked (permission refused: Edit, Bash — write to hello.txt)")
    );
    let long = blocked(&format!("permission refused: Bash — {}", "x".repeat(500)));
    assert!(long.contains("permission refused: Bash") && long.contains('…'), "{long}");
    assert!(long.chars().count() < 300, "{long}");
}

#[test]
fn t7_a_mention_of_the_lead_and_the_reminders() {
    use wzdr_core::lead::reminders;
    use wzdr_core::model::{Request, RequestForm, RequestKind};
    let named = json!({"mentions": ["lead"]});
    let got = told(&[event(7, "worker-1", "card.commented", named.clone())], &[], &[]);
    assert_eq!(kinds(&got), vec![NoticeKind::Mentioned]);
    assert!(got[0].text.contains("worker-1"), "{}", got[0].text);
    // The verdict's comment names the lead too.
    let verdict = json!({"verdict": "changes", "mentions": ["lead"]});
    let got = told(&[event(7, "qc-1", "card.reviewed", verdict)], &[], &[]);
    assert_eq!(kinds(&got), vec![NoticeKind::Mentioned]);
    // The lead's own comment, a comment that names only the user, one that names nobody: none.
    assert_eq!(told(&[event(7, "lead", "card.commented", named)], &[], &[]), []);
    let user = json!({"mentions": ["user"]});
    assert_eq!(told(&[event(7, "worker-1", "card.commented", user)], &[], &[]), []);
    assert_eq!(told(&[event(7, "worker-1", "card.commented", json!({}))], &[], &[]), []);

    let request = |id, card_id| Request {
        id,
        card_id,
        kind: RequestKind::Decision,
        text: "which?".into(),
        form: RequestForm::default(),
        asked_by: "worker-1".into(),
        run_id: None,
        asked_at: NOW,
        answer: None,
        answered_by: None,
        answered_at: Some(NOW),
        withdrawn_at: None,
        applied_by: None,
        applied_at: None,
        applied_note: None,
    };
    let lines = reminders(&[request(7, 12), request(8, 3)]);
    assert_eq!(lines.len(), 2);
    for (line, (id, card)) in lines.iter().zip([(7, 12), (8, 3)]) {
        assert!(line.contains(&format!("request {id} (card {card})")), "{line}");
        assert!(line.contains(&format!("wzdr request applied {id}")), "{line}");
    }
    assert!(reminders(&[]).is_empty());
}

#[test]
fn t22_the_lead_is_told_of_the_cards_it_may_validate() {
    let mut approved = card(Status::Review);
    approved.review_state = Some(ReviewState::Approved);
    approved.reviewed_by = Some("qc-1".into());
    approved.reviewed_harness = Some("claude".into());
    let approve = json!({"verdict": "approve", "sha": "abc", "harness": "claude"});
    let verdict = event(7, "qc-1", "card.reviewed", approve);
    let events = std::slice::from_ref(&verdict);
    let said = |cards: &[Card], authors: &[(i64, &str)], settings: &Settings| {
        let authors: BTreeMap<i64, String> =
            authors.iter().map(|(id, h)| (*id, (*h).to_owned())).collect();
        kinds(&notices(events, cards, &BTreeMap::new(), &authors, settings))
    };
    let on = Settings::default();
    let told_of = vec![NoticeKind::AwaitingValidation];
    assert_eq!(said(std::slice::from_ref(&approved), &[], &on), told_of);
    // The lead is the assignee: not told.
    let mut assigned = approved.clone();
    assigned.assignee = Some("lead".into());
    assert_eq!(said(&[assigned], &[], &on), []);
    // The approval is not independent: `require`, the author's own harness (from `authors`).
    let require = Settings { cross_harness: wzdr_core::model::CrossHarness::Require, ..on.clone() };
    assert_eq!(said(std::slice::from_ref(&approved), &[(1, "claude")], &require), []);
    assert_eq!(said(std::slice::from_ref(&approved), &[(1, "other")], &require), told_of);
    // A card that is not among `cards` (archived since): not told.
    assert_eq!(said(&[], &[], &on), []);
    // Delegation off: told of none, as in I1.
    let off = Settings { delegation: false, ..on };
    assert_eq!(said(&[approved], &[], &off), []);
}

#[test]
fn t04_an_archived_worktree_has_its_own_sentence_and_a_merged_one_keeps_its_own() {
    let merged = event(7, "system", "card.worktree_kept", json!({"run": 3}));
    let archived = event(8, "system", "card.worktree_kept", json!({"archived": true}));
    let got = told(&[merged, archived], &[], &[]);

    assert_eq!(kinds(&got), [NoticeKind::WorktreeKept, NoticeKind::WorktreeKept]);
    assert!(got[0].text.starts_with("merged, but its worktree is kept"), "{}", got[0].text);
    assert!(!got[0].text.contains("or git could not say"), "{}", got[0].text);
    assert!(got[1].text.starts_with("archived, but its worktree is kept"), "{}", got[1].text);
    let both = "it holds uncommitted work, or git could not say that it holds none";
    assert!(got[1].text.contains(both), "{}", got[1].text);
}
