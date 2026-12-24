//! What waits for the user, the sessions and the answers given (plan §10).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use wzdr_core::home::{
    ANSWERS_DAYS, ANSWERS_SHOWN, Awaiting, Home, agent_applies, answers, awaiting, count, lines,
    sessions,
};
use wzdr_core::model::{
    Card, EndCause, Mention, Outcome, Priority, Request, RequestForm, RequestKind, Run, RunKind,
    Status, Usage,
};
use wzdr_core::snapshot::Why;

const NOW: i64 = 1_800_000_000_000;
const DAY: i64 = 86_400_000;

fn card(id: i64, status: Status, entered: i64) -> Card {
    Card {
        pull_request: None,
        id,
        project_id: 1,
        parent_id: None,
        title: format!("card {id}"),
        description: String::new(),
        status,
        position: 1.0,
        priority: Priority::Medium,
        assignee: None,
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
        entered_at: entered,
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

fn request(id: i64, card_id: i64) -> Request {
    Request {
        id,
        card_id,
        kind: RequestKind::Decision,
        text: format!("question {id}"),
        form: RequestForm::default(),
        asked_by: "worker-1".into(),
        run_id: None,
        asked_at: NOW - 1_000 + id,
        answer: None,
        answered_by: None,
        answered_at: None,
        withdrawn_at: None,
        applied_by: None,
        applied_at: None,
        applied_note: None,
    }
}

fn mention(id: i64, card_id: i64, at: i64) -> Mention {
    Mention {
        id,
        comment_id: id,
        card_id,
        author: "worker-1".into(),
        excerpt: "look".into(),
        created_at: at,
    }
}

fn validate(by: &str, delegation: bool) -> Why {
    Why::AwaitingValidation { approved_by: by.into(), delegation }
}

fn user(who: &str) -> String {
    who.to_owned()
}

fn reasons(rows: &[(i64, Why)]) -> BTreeMap<i64, Why> {
    rows.iter().cloned().collect()
}

#[test]
fn t2_one_card_of_each_reason() {
    let cards = [
        card(1, Status::Review, NOW - 5),
        card(2, Status::Review, NOW - 4),
        card(3, Status::Review, NOW - 3),
        card(4, Status::InProgress, NOW - 2),
        card(5, Status::InProgress, NOW - 1),
        card(6, Status::Todo, NOW),
    ];
    let mut gesture = cards[3].clone();
    gesture.gesture_for = Some(1);
    let mut cards = cards.to_vec();
    cards[3] = gesture;
    let why = reasons(&[
        (1, validate("qc-1", false)),
        (2, validate("qc-1", true)),
        (3, Why::ReviewerActs { who: user("user") }),
        (4, Why::AssigneeActs { who: user("user") }),
        // A frozen card of the user is in no list; a card of the lead neither.
        (
            5,
            Why::Frozen {
                by: "user".into(),
                reason: "wait".into(),
                until_cards: vec![],
                until_request: None,
            },
        ),
        (6, Why::AssigneeActs { who: user("lead") }),
    ]);
    let mut archived = card(9, Status::Todo, NOW);
    archived.archived_at = Some(NOW);
    let mut all = cards.clone();
    all.push(archived);
    let requests = [request(1, 1), request(2, 9)];
    let got = awaiting(&all, &why, &requests, &[]);
    assert_eq!(got.requests.iter().map(|r| r.id).collect::<Vec<_>>(), [1]);
    let validations: Vec<_> =
        got.validations.iter().map(|v| (v.card.id, v.lead_validates)).collect();
    assert_eq!(validations, [(1, false), (2, true)]);
    assert_eq!(got.reviews.iter().map(|c| c.id).collect::<Vec<_>>(), [3]);
    assert_eq!(
        got.gestures.iter().map(|c| (c.id, c.gesture_for)).collect::<Vec<_>>(),
        [(4, Some(1))]
    );
    // A request, a card to validate the lead may not, a review, a gesture: the lead's is not counted.
    assert_eq!(count(&got, true), 4);
    // Answered and withdrawn requests are not open.
    let mut answered = request(3, 1);
    answered.answered_at = Some(NOW);
    let mut withdrawn = request(4, 1);
    withdrawn.withdrawn_at = Some(NOW);
    assert!(awaiting(&all, &why, &[answered, withdrawn], &[]).requests.is_empty());
}

#[test]
fn t3_a_card_is_in_one_list_and_counted_once() {
    // A card to validate and assigned to the user: once, under validations.
    let mut both = card(1, Status::Review, NOW);
    both.assignee = Some("user".into());
    let why = reasons(&[(1, validate("qc-1", false))]);
    let got = awaiting(&[both], &why, &[], &[]);
    assert_eq!((got.validations.len(), got.reviews.len(), got.gestures.len()), (1, 0, 0));
    assert_eq!(count(&got, true), 1);
    // Two unread mentions of one card count once, the mention list holds both, newest first.
    let cards = [card(2, Status::Todo, NOW)];
    let got =
        awaiting(&cards, &BTreeMap::new(), &[], &[mention(1, 2, NOW - 9), mention(2, 2, NOW)]);
    assert_eq!(got.mentions.iter().map(|m| m.id).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(count(&got, true), 1);
}

#[test]
fn t21_a_card_the_lead_cannot_validate_is_counted() {
    // The reason says `delegation: false` for a card the lead approved, and for one it worked on:
    // both are listed with `lead_validates` false and both are counted.
    let cards = [card(1, Status::Review, NOW), card(2, Status::Review, NOW)];
    let why = reasons(&[(1, validate("lead", false)), (2, validate("qc-1", false))]);
    let got = awaiting(&cards, &why, &[], &[]);
    assert!(got.validations.iter().all(|v| !v.lead_validates));
    assert_eq!(count(&got, true), 2);
}

#[test]
fn t4_the_answers_given() {
    let answered = |id: i64, ago: i64, applied: Option<i64>| {
        let mut r = request(id, 1);
        r.answered_at = Some(NOW - ago);
        r.applied_at = applied.map(|a| NOW - a);
        r.applied_by = applied.map(|_| "lead".into());
        r
    };
    let got = answers(
        &[
            answered(1, 30 * DAY, None),
            answered(2, 9 * DAY, Some(8 * DAY)),
            answered(3, 3 * DAY, Some(2 * DAY)),
        ],
        &[],
        NOW,
    );
    assert_eq!(got.iter().map(|r| r.request.id).collect::<Vec<_>>(), [1, 3]);
    assert_eq!(ANSWERS_DAYS, 7);
    // A withdrawn request, and one never answered, are no answer.
    let mut withdrawn = answered(4, DAY, None);
    withdrawn.withdrawn_at = Some(NOW);
    assert!(answers(&[withdrawn, request(5, 1)], &[], NOW).is_empty());
    // Twelve give ten, unapplied first.
    let twelve: Vec<Request> = (1..=12)
        .map(|i| if i <= 2 { answered(i, DAY, Some(DAY / 2)) } else { answered(i, i * 1000, None) })
        .collect();
    let got = answers(&twelve, &[], NOW);
    assert_eq!(got.len(), ANSWERS_SHOWN);
    assert!(got[..8].iter().all(|r| r.request.applied_at.is_none()), "{got:?}");
    assert_eq!(got[0].request.id, 3);
}

#[test]
fn t41_an_answer_an_agent_will_apply_is_not_offered_to_the_user() {
    let mut of_agent = card(1, Status::InProgress, NOW - 5);
    of_agent.assignee = Some("worker".into());
    let mut of_user = card(2, Status::InProgress, NOW - 4);
    of_user.assignee = Some("user".into());
    let mut of_lead = card(3, Status::InProgress, NOW - 3);
    of_lead.assignee = Some("lead".into());
    let mut gone = card(4, Status::InProgress, NOW - 2);
    gone.archived_at = Some(NOW);
    let cards = [of_agent, of_user, of_lead, gone];

    // A card worked by a role has its answer applied by the role's next session: the user is not
    // the one to do it. A card of the user's or the lead's, and no card at all, are.
    assert_eq!(agent_applies(1, &cards), true);
    for id in [2, 3, 4, 9] {
        assert_eq!(agent_applies(id, &cards), false, "card {id}");
    }

    // The answer says it beside its request (newest first, the two answered at the same instant).
    let mut answered = request(11, 1);
    answered.answered_at = Some(NOW);
    let mut mine = request(12, 2);
    mine.answered_at = Some(NOW);
    let got = answers(&[answered, mine], &cards, NOW);
    assert_eq!(
        got.iter().map(|r| (r.request.id, r.agent_applies)).collect::<Vec<_>>(),
        [(12, false), (11, true)]
    );
}

fn run(id: i64, kind: RunKind, started: i64, ended: Option<i64>) -> Run {
    Run {
        id,
        card_id: 1,
        kind,
        role: (kind != RunKind::Merge).then(|| "worker".into()),
        instance: (kind != RunKind::Merge).then_some(id as u32),
        harness: Some("claude".into()),
        entry_seq: 1,
        session: None,
        resumed_from: None,
        sandboxed: true,
        trial: false,
        started_at: started,
        ended_at: ended,
        outcome: ended.map(|_| Outcome::Succeeded),
        cause: ended.map(|_| EndCause::Delivered),
        note: None,
        verify: None,
        reset_at: None,
        head_sha: None,
        usage: Usage::default(),
    }
}

#[test]
fn t5_the_sessions() {
    let runs = [
        run(1, RunKind::Merge, NOW - 9, None),
        run(2, RunKind::Review, NOW - 8, None),
        run(3, RunKind::Work, NOW - 7, None),
        run(4, RunKind::Work, NOW - 20, None),
        run(5, RunKind::Work, NOW - 30, Some(NOW - 10)),
    ];
    let got = sessions(&runs, &[card(1, Status::InProgress, NOW)]);
    assert_eq!(got.iter().map(|s| s.run).collect::<Vec<_>>(), [4, 3, 2, 1]);
    assert_eq!(got[0].who, "worker-4");
    assert_eq!(got[3].who, "merge");
    assert_eq!(got[0].title, "card 1");
}

#[test]
fn t2_the_lines_the_command_line_prints() {
    let cards = [card(1, Status::Review, NOW)];
    let why = reasons(&[(1, validate("qc-1", true))]);
    let a: Awaiting = awaiting(&cards, &why, &[request(1, 1)], &[]);
    let home = Home {
        count: count(&a, true),
        awaiting: a,
        answers: vec![],
        sessions: vec![],
        lead_present: true,
        last_event: 3,
    };
    let got = lines(&home);
    assert!(got[0].starts_with("1 waiting"), "{got:?}");
    assert!(got.iter().any(|l| l.contains("request 1 (card 1)")), "{got:?}");
    assert!(got.iter().any(|l| l.contains("the lead may validate: card 1")), "{got:?}");
    let empty = Home { awaiting: awaiting(&[], &BTreeMap::new(), &[], &[]), count: 0, ..home };
    assert_eq!(lines(&empty), ["nothing waits for you"]);
}

#[test]
fn t7_a_card_whose_run_was_stopped_waits_to_be_relaunched() {
    let cards = [card(1, Status::InProgress, NOW - 5), card(2, Status::InProgress, NOW - 4)];
    let why = reasons(&[
        (1, Why::AlreadyRan { run: 11, cause: EndCause::ByHuman }),
        // A run that failed is not a stop: nothing is to relaunch by hand, the incidents hold it.
        (2, Why::AlreadyRan { run: 12, cause: EndCause::HarnessError }),
    ]);
    let a: Awaiting = awaiting(&cards, &why, &[], &[]);

    assert_eq!(a.stopped.iter().map(|c| c.id).collect::<Vec<_>>(), [1]);
    assert_eq!(count(&a, true), 1, "the lead away or present, a stop waits the same");

    let home = Home {
        count: count(&a, false),
        awaiting: a,
        answers: vec![],
        sessions: vec![],
        lead_present: false,
        last_event: 3,
    };
    let got = lines(&home);
    assert!(got.iter().any(|l| l.contains("stopped, to relaunch: card 1")), "{got:?}");
}

#[test]
fn t6_without_a_lead_the_card_it_may_validate_waits_for_the_user() {
    let cards = [card(1, Status::Review, NOW - 5), card(2, Status::Review, NOW - 4)];
    let why = reasons(&[(1, validate("qc-1", false)), (2, validate("qc-1", true))]);
    let a: Awaiting = awaiting(&cards, &why, &[], &[]);

    // A lead session is present: the card it may validate waits for it, out of the user's count.
    assert_eq!(count(&a, true), 1);
    // No lead session: nobody else will ever validate it. It is the user's, and the count says so.
    assert_eq!(count(&a, false), 2);

    let away = Home {
        count: count(&a, false),
        awaiting: a.clone(),
        answers: vec![],
        sessions: vec![],
        lead_present: false,
        last_event: 3,
    };
    let got = lines(&away);
    assert!(got.iter().any(|l| l.contains("to validate: card 2")), "{got:?}");
    assert!(!got.iter().any(|l| l.contains("the lead may validate")), "{got:?}");
    let here = Home { count: count(&a, true), awaiting: a, lead_present: true, ..away };
    let got = lines(&here);
    assert!(got.iter().any(|l| l.contains("the lead may validate: card 2")), "{got:?}");
}
