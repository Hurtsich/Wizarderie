//! The dispatcher's decision (plan §8), one function for each numbered test of the card.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::dispatch::{RETRY_DELAY_MS, pick_reviewer, plan};
use wzdr_core::model::{
    Card, CrossHarness, Duty, EndCause, Freeze, Network, Priority, Proposal, ReviewState, Role,
    RunKind, SandboxMode, Settings, Status,
};
use wzdr_core::snapshot::{
    CardFacts, HarnessState, Launch, Plan, RunBrief, SandboxState, Snapshot, Why,
};

const NOW: i64 = 1_800_000_000_000;

fn role(name: &str, duty: Duty, harness: &str) -> Role {
    Role {
        name: name.into(),
        duty,
        harness: harness.into(),
        model: None,
        effort: None,
        prompt: String::new(),
        skills: Vec::new(),
        max_instances: 2,
        network: Network::Host,
        sandbox: SandboxMode::Enforced,
        builtin: true,
        active: true,
    }
}

fn facts(id: i64, status: Status) -> CardFacts {
    CardFacts {
        pull_request_detail: None,
        pull_request_reason: None,
        card: Card {
            pull_request: None,
            id,
            project_id: 1,
            parent_id: None,
            title: format!("card {id}"),
            description: String::new(),
            status,
            position: id as f64,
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
        },
        runs: Vec::new(),
        open_request: None,
        branch_ahead: None,
        author_harness: None,
        project_problem: None,
    }
}

/// A `done` card with something to merge.
fn done(id: i64) -> CardFacts {
    let mut f = facts(id, Status::Done);
    f.branch_ahead = Some(2);
    f
}

fn harness(id: &str) -> HarnessState {
    HarnessState {
        id: id.into(),
        available: true,
        detail: String::new(),
        reason: None,
        needs_network: true,
        recent: Vec::new(),
        resumed_at: None,
    }
}

fn snapshot(cards: Vec<CardFacts>) -> Snapshot {
    Snapshot {
        now: NOW,
        settings: Settings::default(),
        roles: vec![role("worker", Duty::Work, "claude"), role("qc", Duty::Review, "claude")],
        cards,
        active: Vec::new(),
        harnesses: vec![harness("claude")],
        sandbox: SandboxState { ok: true, detail: String::new() },
    }
}

/// An ended work run of card 1, in its first entry.
fn run(id: i64, cause: EndCause, ended_at: i64) -> RunBrief {
    RunBrief {
        id,
        card: 1,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("claude".into()),
        entry_seq: 1,
        session: Some(format!("session-{id}")),
        started_at: ended_at - 1_000,
        ended_at: Some(ended_at),
        cause: Some(cause),
        reset_at: None,
        trial: false,
    }
}

fn running(id: i64, card: i64, kind: RunKind, role: &str, instance: u32) -> RunBrief {
    RunBrief {
        id,
        card,
        kind,
        role: (kind != RunKind::Merge).then(|| role.into()),
        instance: (kind != RunKind::Merge).then_some(instance),
        harness: (kind != RunKind::Merge).then(|| "claude".into()),
        entry_seq: 1,
        session: None,
        started_at: NOW - 5_000,
        ended_at: None,
        cause: None,
        reset_at: None,
        trial: false,
    }
}

/// Suspends `claude`: one usage limit, long enough ago for a trial to be due.
fn limited(s: &mut Snapshot) {
    s.harnesses[0].recent = vec![run(90, EndCause::HarnessLimit, NOW - 3_600_000)];
}

fn why(s: &Snapshot, card: i64) -> Why {
    plan(s).why.remove(&card).expect("every card has a reason")
}

fn launched(p: &Plan) -> Vec<i64> {
    p.launches.iter().map(|l| l.card).collect()
}

/// The reason of a single card, which launches nothing.
fn held(f: CardFacts, change: impl FnOnce(&mut Snapshot)) -> Why {
    let mut s = snapshot(vec![f]);
    change(&mut s);
    let mut p = plan(&s);
    assert_eq!(p.launches, Vec::new());
    p.why.remove(&1).expect("every card has a reason")
}

#[test]
fn t1_a_todo_card_with_an_active_worker_is_launched() {
    let p = plan(&snapshot(vec![facts(1, Status::Todo)]));
    assert_eq!(
        p.launches,
        vec![Launch {
            card: 1,
            kind: RunKind::Work,
            role: Some("worker".into()),
            instance: Some(1),
            harness: Some("claude".into()),
            entry_seq: 1,
            resumed_from: None,
            session: None,
            sandboxed: true,
            trial: false,
        }]
    );
    assert_eq!(
        p.why[&1],
        Why::WillLaunch { kind: RunKind::Work, role: Some("worker".into()), instance: Some(1) }
    );
}

#[test]
fn t2_backlog() {
    assert_eq!(held(facts(1, Status::Backlog), |_| {}), Why::Backlog);
}

#[test]
fn t2_proposal() {
    let mut f = facts(1, Status::Backlog);
    f.card.proposal = Some(Proposal::Open);
    assert_eq!(held(f, |_| {}), Why::Proposal);
}

fn freeze() -> Freeze {
    Freeze {
        by: "lead".into(),
        reason: "waits for the schema".into(),
        since: NOW,
        until_cards: vec![2],
        until_request: Some(3),
    }
}

#[test]
fn t2_frozen() {
    let mut f = facts(1, Status::Todo);
    f.card.frozen = Some(freeze());
    let expected = Why::Frozen {
        by: "lead".into(),
        reason: "waits for the schema".into(),
        until_cards: vec![2],
        until_request: Some(3),
    };
    assert_eq!(held(f, |_| {}), expected);
}

#[test]
fn t2_running() {
    let got = held(facts(1, Status::InProgress), |s| {
        s.active = vec![running(7, 1, RunKind::Work, "worker", 2)];
    });
    let expected =
        Why::Running { run: 7, kind: RunKind::Work, who: "worker-2".into(), since: NOW - 5_000 };
    assert_eq!(got, expected);
}

#[test]
fn t2_awaiting_answer() {
    let mut f = facts(1, Status::InProgress);
    f.runs = vec![run(5, EndCause::Asked, NOW - 60_000)];
    f.open_request = Some(4);
    assert_eq!(held(f, |_| {}), Why::AwaitingAnswer { request: 4 });
}

#[test]
fn t2_no_assignee() {
    let mut f = facts(1, Status::Todo);
    f.card.assignee = None;
    assert_eq!(held(f, |_| {}), Why::NoAssignee);
}

#[test]
fn t2_assignee_acts() {
    for who in ["user", "lead"] {
        let mut f = facts(1, Status::Todo);
        f.card.assignee = Some(who.into());
        assert_eq!(held(f, |_| {}), Why::AssigneeActs { who: who.into() });
    }
}

#[test]
fn t2_role_unknown() {
    let mut f = facts(1, Status::Todo);
    f.card.assignee = Some("ghost".into());
    assert_eq!(held(f, |_| {}), Why::RoleUnknown { role: "ghost".into() });
    // A review role does no work.
    let mut f = facts(1, Status::Todo);
    f.card.assignee = Some("qc".into());
    assert_eq!(held(f, |_| {}), Why::RoleUnknown { role: "qc".into() });
}

#[test]
fn t2_role_inactive() {
    let got = held(facts(1, Status::Todo), |s| s.roles[0].active = false);
    assert_eq!(got, Why::RoleInactive { role: "worker".into() });
}

#[test]
fn t2_no_reviewer() {
    let got = held(facts(1, Status::Review), |s| s.roles[1].active = false);
    assert_eq!(got, Why::NoReviewer);
}

#[test]
fn t2_no_independent_reviewer() {
    // The same whether the dispatcher picks the reviewer or the card names it.
    for named in [None, Some("qc".to_string())] {
        let mut f = facts(1, Status::Review);
        f.card.reviewer = named;
        f.author_harness = Some("claude".into());
        let got = held(f, |s| s.settings.cross_harness = CrossHarness::Require);
        assert_eq!(got, Why::NoIndependentReviewer { author_harness: "claude".into() });
    }
}

#[test]
fn t2_reviewer_acts() {
    let mut f = facts(1, Status::Review);
    f.card.reviewer = Some("lead".into());
    assert_eq!(held(f, |_| {}), Why::ReviewerActs { who: "lead".into() });
}

#[test]
fn t2_harness_unavailable() {
    let got = held(facts(1, Status::Todo), |s| {
        s.harnesses[0].available = false;
        s.harnesses[0].detail = "not installed".into();
    });
    let expected = Why::HarnessUnavailable {
        harness: "claude".into(),
        reason: None,
        detail: "not installed".into(),
    };
    assert_eq!(got, expected);
}

#[test]
fn t2_harness_suspended() {
    let got = held(facts(1, Status::Todo), |s| {
        s.harnesses[0].recent = vec![run(90, EndCause::HarnessAuth, NOW - 1_000)];
    });
    let expected = Why::HarnessSuspended {
        harness: "claude".into(),
        cause: EndCause::HarnessAuth,
        since: NOW - 1_000,
        next_trial_at: NOW - 1_000 + 600_000,
    };
    assert_eq!(got, expected);
}

#[test]
fn t2_sandbox_unavailable() {
    let got = held(facts(1, Status::Todo), |s| {
        s.sandbox = SandboxState { ok: false, detail: "no bwrap".into() };
    });
    assert_eq!(got, Why::SandboxUnavailable { detail: "no bwrap".into() });
}

#[test]
fn t2_network_rule() {
    let got = held(facts(1, Status::Todo), |s| s.roles[0].network = Network::None);
    assert_eq!(got, Why::NetworkRule { role: "worker".into(), harness: "claude".into() });
    // A harness that does without runs there.
    let mut s = snapshot(vec![facts(1, Status::Todo)]);
    s.roles[0].network = Network::None;
    s.harnesses[0].needs_network = false;
    assert_eq!(launched(&plan(&s)), vec![1]);
}

#[test]
fn t2_role_at_cap() {
    let got = held(facts(1, Status::Todo), |s| {
        s.roles[0].max_instances = 1;
        s.active = vec![running(7, 2, RunKind::Work, "worker", 1)];
    });
    assert_eq!(got, Why::RoleAtCap { role: "worker".into(), cap: 1 });
}

#[test]
fn t2_board_at_cap() {
    let got = held(facts(1, Status::Todo), |s| {
        s.settings.max_runs = 1;
        s.active = vec![running(7, 2, RunKind::Work, "worker", 1)];
    });
    assert_eq!(got, Why::BoardAtCap { cap: 1, ahead: vec![2] });
}

#[test]
fn t2_retry_scheduled() {
    let mut f = facts(1, Status::InProgress);
    f.runs = vec![run(5, EndCause::Timeout, NOW - 1_000)];
    let expected =
        Why::RetryScheduled { at: NOW - 1_000 + RETRY_DELAY_MS, after: EndCause::Timeout };
    assert_eq!(held(f, |_| {}), expected);
}

#[test]
fn t2_already_ran() {
    let mut f = facts(1, Status::InProgress);
    f.runs = vec![run(5, EndCause::Delivered, NOW - 1_000)];
    assert_eq!(held(f, |_| {}), Why::AlreadyRan { run: 5, cause: EndCause::Delivered });
}

#[test]
fn t2_rework_cap_reached() {
    let mut f = facts(1, Status::InProgress);
    f.card.rework_rounds = 3;
    assert_eq!(held(f, |_| {}), Why::ReworkCapReached { rounds: 3 });
}

#[test]
fn t2_awaiting_validation() {
    let mut f = facts(1, Status::Review);
    f.card.review_state = Some(ReviewState::Approved);
    f.card.reviewed_by = Some("qc-1".into());
    // An approval with no harness is not independent: the fixture says whose it is.
    f.card.reviewed_harness = Some("claude".into());
    let expected = Why::AwaitingValidation { approved_by: "qc-1".into(), delegation: true };
    assert_eq!(held(f, |_| {}), expected);
}

#[test]
fn t2_merge_queued() {
    let mut s = snapshot(vec![done(1), done(2)]);
    s.cards[1].branch_ahead = Some(1);
    s.active = vec![running(7, 2, RunKind::Merge, "", 0)];
    assert_eq!(why(&s, 1), Why::MergeQueued { behind: 2 });
    assert_eq!(plan(&s).launches, Vec::new());
    // Another project's merge holds nothing.
    s.cards[1].card.project_id = 2;
    assert_eq!(launched(&plan(&s)), vec![1]);
}

#[test]
fn t2_merged() {
    let mut f = done(1);
    f.card.merged_sha = Some("abc123".into());
    assert_eq!(held(f, |_| {}), Why::Merged { sha: "abc123".into() });
}

#[test]
fn t2_nothing_to_merge() {
    // Recorded by a merge that found nothing: git alone settles nothing.
    let mut empty = done(1);
    empty.branch_ahead = Some(0);
    assert_eq!(launched(&plan(&snapshot(vec![empty]))), vec![1]);
    let mut recorded = done(1);
    recorded.card.merged_sha = Some(String::new());
    assert_eq!(held(recorded, |_| {}), Why::NothingToMerge);
}

#[test]
fn t2_paused() {
    let got = held(facts(1, Status::Todo), |s| s.settings.paused = true);
    assert_eq!(got, Why::Paused);
}

#[test]
fn t2_project_not_ready() {
    let mut f = facts(1, Status::Todo);
    f.project_problem = Some("not a repository".into());
    assert_eq!(held(f, |_| {}), Why::ProjectNotReady { detail: "not a repository".into() });
}

/// What makes one gate hold a card; `name` is the code of its reason.
type Gate = (&'static str, fn(&mut Snapshot));

fn code(why: &Why) -> String {
    let value = serde_json::to_value(why).unwrap();
    value["code"].as_str().unwrap().to_owned()
}

const GATES: [Gate; 8] = [
    ("paused", |s| s.settings.paused = true),
    ("project_not_ready", |s| s.cards[0].project_problem = Some("gone".into())),
    ("harness_unavailable", |s| s.harnesses[0].available = false),
    ("harness_suspended", |s| {
        s.harnesses[0].recent = vec![run(90, EndCause::HarnessAuth, NOW - 1_000)];
    }),
    ("sandbox_unavailable", |s| s.sandbox.ok = false),
    ("network_rule", |s| s.roles[0].network = Network::None),
    ("role_at_cap", |s| {
        s.roles[0].max_instances = 1;
        s.active.push(running(7, 2, RunKind::Work, "worker", 1));
    }),
    ("board_at_cap", |s| {
        s.settings.max_runs = 1;
        s.active.push(running(8, 3, RunKind::Review, "qc", 1));
    }),
];

#[test]
fn t3_the_first_gate_is_the_reason() {
    for pair in GATES.windows(2) {
        let [(first, hold_first), (second, hold_second)] = pair else { unreachable!() };
        let mut alone = snapshot(vec![facts(1, Status::Todo)]);
        hold_second(&mut alone);
        assert_eq!(code(&why(&alone, 1)), *second);
        let mut both = snapshot(vec![facts(1, Status::Todo)]);
        hold_first(&mut both);
        hold_second(&mut both);
        assert_eq!(code(&why(&both, 1)), *first, "{first} before {second}");
    }
}

#[test]
fn t3_a_merge_meets_the_gates_in_the_same_order() {
    // The board's cap does not hold a merge: another merge of the project is the last gate.
    let merge_held = |gates: &[fn(&mut Snapshot)]| {
        let mut s = snapshot(vec![done(1), done(2)]);
        for gate in gates {
            gate(&mut s);
        }
        code(&why(&s, 1))
    };
    let queued: fn(&mut Snapshot) = |s| s.active.push(running(7, 2, RunKind::Merge, "", 0));
    let sandbox: fn(&mut Snapshot) = |s| s.sandbox.ok = false;
    assert_eq!(merge_held(&[queued]), "merge_queued");
    assert_eq!(merge_held(&[queued, sandbox]), "sandbox_unavailable");
    assert_eq!(merge_held(&[sandbox, GATES[1].1]), "project_not_ready");
    assert_eq!(merge_held(&[GATES[1].1, GATES[0].1]), "paused");
}

#[test]
fn t4_caps_of_the_role_and_of_the_board() {
    let cards = || (1..=3).map(|id| facts(id, Status::Todo)).collect::<Vec<_>>();
    let mut s = snapshot(cards());
    let p = plan(&s);
    assert_eq!(launched(&p), vec![1, 2]);
    assert_eq!(p.launches.iter().map(|l| l.instance).collect::<Vec<_>>(), [Some(1), Some(2)]);
    assert_eq!(p.why[&3], Why::RoleAtCap { role: "worker".into(), cap: 2 });

    s.settings.max_runs = 1;
    let p = plan(&s);
    assert_eq!(launched(&p), vec![1]);
    for id in [2, 3] {
        assert_eq!(p.why[&id], Why::BoardAtCap { cap: 1, ahead: vec![1] });
    }

    // The lowest free instance, not the next after the highest.
    let mut s = snapshot(vec![facts(1, Status::Todo)]);
    s.active = vec![running(7, 9, RunKind::Work, "worker", 2)];
    assert_eq!(plan(&s).launches[0].instance, Some(1));
}

#[test]
fn t5_the_order_of_candidates() {
    let mut s = snapshot(vec![facts(1, Status::Todo), facts(2, Status::Review), done(3)]);
    s.settings.max_runs = 1;
    s.cards[0].card.priority = Priority::Urgent;
    let p = plan(&s);
    assert_eq!(launched(&p), vec![3, 2]);
    assert_eq!(p.why[&1], Why::BoardAtCap { cap: 1, ahead: vec![2] });

    // Among works: priority, then position, then id.
    let mut s = snapshot((1..=5).map(|id| facts(id, Status::Todo)).collect());
    s.roles[0].max_instances = 9;
    s.settings.max_runs = 9;
    let set = |f: &mut CardFacts, priority, position| {
        f.card.priority = priority;
        f.card.position = position;
    };
    set(&mut s.cards[0], Priority::High, 1.0);
    set(&mut s.cards[1], Priority::Urgent, 9.0);
    set(&mut s.cards[2], Priority::Urgent, 5.0);
    set(&mut s.cards[3], Priority::Low, 0.0);
    set(&mut s.cards[4], Priority::Urgent, 5.0);
    assert_eq!(launched(&plan(&s)), vec![3, 5, 2, 1, 4]);

    // A work run that resumes comes before a new one, whatever the priority.
    let mut s = snapshot(vec![facts(1, Status::InProgress), facts(2, Status::Todo)]);
    s.cards[0].runs = vec![run(5, EndCause::ServerShutdown, NOW - 1_000)];
    s.cards[1].card.priority = Priority::Urgent;
    assert_eq!(launched(&plan(&s)), vec![1, 2]);
}

#[test]
fn t6_a_machine_failure_is_retried_once() {
    let mut s = snapshot(vec![facts(1, Status::InProgress)]);
    s.cards[0].runs = vec![run(5, EndCause::Timeout, NOW - RETRY_DELAY_MS + 1)];
    assert_eq!(why(&s, 1), Why::RetryScheduled { at: NOW + 1, after: EndCause::Timeout });
    assert_eq!(plan(&s).launches, Vec::new());

    s.cards[0].runs = vec![run(5, EndCause::Timeout, NOW - RETRY_DELAY_MS)];
    let p = plan(&s);
    assert_eq!(p.launches[0].resumed_from, Some(5));
    assert_eq!(p.launches[0].session.as_deref(), Some("session-5"));

    s.cards[0].runs =
        vec![run(6, EndCause::Timeout, NOW - 60_000), run(5, EndCause::Timeout, NOW - 120_000)];
    assert_eq!(why(&s, 1), Why::AlreadyRan { run: 6, cause: EndCause::Timeout });

    // A stop of the server before it does not eat the retry.
    s.cards[0].runs = vec![
        run(6, EndCause::Timeout, NOW - 60_000),
        run(5, EndCause::ServerShutdown, NOW - 120_000),
    ];
    assert_eq!(launched(&plan(&s)), vec![1]);
}

#[test]
fn t7_a_stop_of_the_server_resumes_and_a_stop_by_hand_does_not() {
    let mut s = snapshot(vec![facts(1, Status::InProgress)]);
    s.cards[0].runs = vec![
        run(7, EndCause::ServerShutdown, NOW - 1),
        run(6, EndCause::ServerShutdown, NOW - 2),
        run(5, EndCause::Timeout, NOW - 3),
    ];
    assert_eq!(plan(&s).launches[0].resumed_from, Some(7));

    for cause in [EndCause::ByHuman, EndCause::Recalled] {
        s.cards[0].runs = vec![run(5, cause, NOW - 60_000)];
        assert_eq!(why(&s, 1), Why::AlreadyRan { run: 5, cause });
    }
}

#[test]
fn t01_a_run_ended_frozen_waits_for_the_thaw_and_is_resumed() {
    let mut s = snapshot(vec![facts(1, Status::InProgress)]);
    s.cards[0].runs = vec![run(5, EndCause::Frozen, NOW - 60_000)];
    s.cards[0].card.frozen = Some(freeze());
    assert!(matches!(why(&s, 1), Why::Frozen { .. }), "{:?}", why(&s, 1));
    assert_eq!(plan(&s).launches, Vec::new());

    s.cards[0].card.frozen = None;
    let p = plan(&s);
    assert_eq!(launched(&p), vec![1]);
    assert_eq!(p.launches[0].resumed_from, Some(5));
    assert_eq!(p.launches[0].session.as_deref(), Some("session-5"));
}

#[test]
fn t8_an_agent_failure_waits_for_a_new_entry() {
    let mut s = snapshot(vec![facts(1, Status::InProgress)]);
    s.cards[0].runs = vec![run(5, EndCause::NoDelivery, NOW - 60_000)];
    assert_eq!(why(&s, 1), Why::AlreadyRan { run: 5, cause: EndCause::NoDelivery });
    s.cards[0].card.entry_seq = 2;
    let p = plan(&s);
    assert_eq!(p.launches[0].entry_seq, 2);
    assert_eq!(p.launches[0].resumed_from, Some(5));

    // Neither a review's session, nor another harness's.
    let mut review = run(6, EndCause::Delivered, NOW - 1);
    review.kind = RunKind::Review;
    review.entry_seq = 2;
    s.cards[0].runs.insert(0, review);
    assert_eq!(plan(&s).launches[0].resumed_from, Some(5));
    s.cards[0].runs.remove(0);
    s.cards[0].runs[0].harness = Some("hermes".into());
    assert_eq!(plan(&s).launches[0].resumed_from, None);
    s.cards[0].runs[0].harness = Some("claude".into());

    // Another role's session is not this one's.
    s.cards[0].runs[0].role = Some("other".into());
    assert_eq!(plan(&s).launches[0].resumed_from, None);
}

#[test]
fn t9_the_third_changes_launches_nothing() {
    let mut f = facts(1, Status::InProgress);
    f.card.review_state = Some(ReviewState::ChangesRequested);
    f.card.rework_rounds = 3;
    assert_eq!(held(f.clone(), |_| {}), Why::ReworkCapReached { rounds: 3 });
    f.card.rework_rounds = 2;
    assert_eq!(launched(&plan(&snapshot(vec![f]))), vec![1]);
}

#[test]
fn t12_a_suspended_harness_gets_one_trial() {
    let mut s = snapshot(vec![facts(1, Status::Todo), facts(2, Status::Todo)]);
    s.cards[0].card.priority = Priority::Urgent;
    s.cards[1].card.status = Status::InProgress;
    s.cards[1].runs = vec![run(90, EndCause::HarnessLimit, NOW - 3_600_000)];
    limited(&mut s);

    let p = plan(&s);
    assert_eq!(launched(&p), vec![2]);
    assert!(p.launches[0].trial);
    assert_eq!(code(&p.why[&1]), "harness_suspended");

    // A review, served before any work, does not take the trial from the card that lost a run.
    let mut with_review = s.clone();
    with_review.cards[0] = facts(1, Status::Review);
    assert_eq!(launched(&plan(&with_review)), vec![2]);

    // A card another gate holds does not keep the trial.
    let mut blocked = s.clone();
    blocked.cards[1].project_problem = Some("gone".into());
    assert_eq!(launched(&plan(&blocked)), vec![1]);

    // Nor does one whose role is full.
    let mut full = s.clone();
    full.roles.push(role("busy", Duty::Work, "claude"));
    full.roles[2].max_instances = 1;
    full.cards[1].card.assignee = Some("busy".into());
    full.active = vec![running(92, 9, RunKind::Work, "busy", 1)];
    assert_eq!(launched(&plan(&full)), vec![1]);

    let mut trial = running(91, 3, RunKind::Work, "worker", 1);
    trial.trial = true;
    s.active = vec![trial];
    let p = plan(&s);
    assert_eq!(p.launches, Vec::new());
    assert_eq!(code(&p.why[&2]), "harness_suspended");
}

#[test]
fn t12_a_merge_is_not_held_by_a_suspension() {
    let mut s = snapshot(vec![done(1)]);
    s.harnesses[0].recent = vec![run(90, EndCause::HarnessAuth, NOW - 1_000)];
    assert_eq!(launched(&plan(&s)), vec![1]);
}

#[test]
fn t14_pick_reviewer() {
    let mut roles = vec![
        role("zed", Duty::Review, "hermes"),
        role("worker", Duty::Work, "agy"),
        role("anna", Duty::Review, "claude"),
    ];
    let all = |_: &str| true;
    let pick = |roles: &[Role], rule, available: &dyn Fn(&str) -> bool| {
        pick_reviewer(roles, Some("claude"), rule, available)
    };
    assert_eq!(pick(&roles, CrossHarness::Off, &all), Ok("anna".into()));
    assert_eq!(pick(&roles, CrossHarness::Prefer, &all), Ok("zed".into()));
    assert_eq!(pick(&roles, CrossHarness::Prefer, &|h| h == "claude"), Ok("anna".into()));
    assert_eq!(pick(&roles, CrossHarness::Require, &all), Ok("zed".into()));
    // Unavailable but independent: the gate of its harness says why nothing starts.
    assert_eq!(pick(&roles, CrossHarness::Require, &|_| false), Ok("zed".into()));
    roles[0].active = false;
    let alone = Why::NoIndependentReviewer { author_harness: "claude".into() };
    assert_eq!(pick(&roles, CrossHarness::Require, &all), Err(alone));
    roles[2].active = false;
    assert_eq!(pick(&roles, CrossHarness::Off, &all), Err(Why::NoReviewer));
}

#[test]
fn t15_merges() {
    let mut s = snapshot(vec![done(1), done(2)]);
    s.settings.max_runs = 1;
    s.active = vec![running(7, 9, RunKind::Work, "worker", 1)];
    let p = plan(&s);
    assert_eq!(
        p.launches,
        vec![Launch {
            card: 1,
            kind: RunKind::Merge,
            role: None,
            instance: None,
            harness: None,
            entry_seq: 1,
            resumed_from: None,
            session: None,
            sandboxed: true,
            trial: false,
        }]
    );
    assert_eq!(p.why[&2], Why::MergeQueued { behind: 1 });

    // A branch with nothing ahead has its merge run too: the run records it.
    s.cards[0].branch_ahead = Some(0);
    assert_eq!(launched(&plan(&s)), vec![1]);
    s.cards[0].card.merged_sha = Some(String::new());
    assert_eq!(why(&s, 1), Why::NothingToMerge);
    s.cards[0].card.merged_sha = Some("abc".into());
    assert_eq!(why(&s, 1), Why::Merged { sha: "abc".into() });

    // No branch seen: the merge's first step finds out, and records it.
    let mut unseen = done(1);
    unseen.branch_ahead = None;
    assert_eq!(launched(&plan(&snapshot(vec![unseen]))), vec![1]);
}

#[test]
fn t16_a_frozen_card_launches_nothing() {
    for status in [Status::Todo, Status::InProgress, Status::Review, Status::Done] {
        let mut f = facts(1, status);
        f.branch_ahead = Some(2);
        f.card.frozen = Some(freeze());
        assert_eq!(code(&held(f, |_| {})), "frozen", "{status:?}");
    }
}

/// A seeded xorshift: the same boards at every run, with no dependency.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len() as u64) as usize]
    }
}

fn random_board(r: &mut Random) -> Snapshot {
    let mut s = snapshot(Vec::new());
    s.settings.max_runs = 1 + r.below(4) as u32;
    s.settings.paused = r.below(20) == 0;
    s.sandbox.ok = r.below(10) != 0;
    s.roles[0].max_instances = 1 + r.below(3) as u32;
    s.roles[1].max_instances = 1 + r.below(3) as u32;
    if r.below(4) == 0 {
        limited(&mut s);
    }
    let causes = [EndCause::Delivered, EndCause::Timeout, EndCause::ServerShutdown];
    for id in 1..=(1 + r.below(14) as i64) {
        let status = r.one(&[
            Status::Backlog,
            Status::Todo,
            Status::InProgress,
            Status::Review,
            Status::Done,
        ]);
        let mut f = facts(id, status);
        f.card.project_id = 1 + r.below(3) as i64;
        f.card.priority = r.one(&[Priority::Low, Priority::High, Priority::Urgent]);
        f.branch_ahead = r.one(&[None, Some(0), Some(1)]);
        if r.below(8) == 0 {
            f.card.frozen = Some(freeze());
        }
        if r.below(4) == 0 {
            let mut ended = run(100 + id, r.one(&causes), NOW - r.below(60_000) as i64);
            ended.card = id;
            f.runs = vec![ended];
        }
        // Some cards are already running, within the caps a board really keeps.
        if r.below(5) == 0 && matches!(status, Status::InProgress | Status::Review) {
            let (kind, name) = match status {
                Status::Review => (RunKind::Review, "qc"),
                _ => (RunKind::Work, "worker"),
            };
            let cap = s.roles.iter().find(|x| x.name == name).unwrap().max_instances;
            let busy = s.active.iter().filter(|x| x.role.as_deref() == Some(name)).count() as u32;
            if busy < cap && s.active.len() < s.settings.max_runs as usize {
                s.active.push(running(200 + id, id, kind, name, busy + 1));
            }
        }
        s.cards.push(f);
    }
    s
}

#[test]
fn t17_no_random_board_breaks_a_cap() {
    let mut r = Random(0x5EED);
    let mut launches = 0;
    for board in 0..200 {
        let s = random_board(&mut r);
        let p = plan(&s);
        launches += p.launches.len();
        assert_eq!(p.why.len(), s.cards.len(), "board {board}");
        let mut cards: Vec<i64> = launched(&p);
        cards.sort_unstable();
        cards.dedup();
        assert_eq!(cards.len(), p.launches.len(), "board {board}: a card twice");
        for l in &p.launches {
            assert!(matches!(p.why[&l.card], Why::WillLaunch { .. }), "board {board}");
            assert!(s.active.iter().all(|a| a.card != l.card), "board {board}: already running");
        }
        for role in &s.roles {
            let mut instances: Vec<u32> = s
                .active
                .iter()
                .filter(|a| a.role.as_deref() == Some(&role.name))
                .filter_map(|a| a.instance)
                .chain(
                    p.launches
                        .iter()
                        .filter(|l| l.role.as_deref() == Some(&role.name))
                        .filter_map(|l| l.instance),
                )
                .collect();
            let total = instances.len();
            instances.sort_unstable();
            instances.dedup();
            assert_eq!(instances.len(), total, "board {board}: an instance twice");
            assert!(instances.iter().all(|i| *i <= role.max_instances), "board {board}");
        }
        let slots = s.active.iter().filter(|a| a.kind != RunKind::Merge).count()
            + p.launches.iter().filter(|l| l.kind != RunKind::Merge).count();
        assert!(slots <= s.settings.max_runs as usize, "board {board}: {slots} slots");
        let projects: Vec<i64> = p
            .launches
            .iter()
            .filter(|l| l.kind == RunKind::Merge)
            .map(|l| s.cards.iter().find(|f| f.card.id == l.card).unwrap().card.project_id)
            .collect();
        for project in &projects {
            assert_eq!(projects.iter().filter(|x| *x == project).count(), 1, "board {board}");
        }
        assert!(p.launches.iter().filter(|l| l.trial).count() <= 1, "board {board}");
    }
    assert!(launches > 100, "the boards launch too little to prove anything: {launches}");
}

#[test]
fn t18_every_reason_is_one_sentence_that_names_what_holds() {
    let at = NOW + 61_000;
    // `NOW` is 2027-01-15 08:00:00 UTC.
    let shown = "2027-01-15 08:01:01 UTC";
    let w = || "worker".to_string();
    let h = || "claude".to_string();
    let cases: Vec<(Why, Vec<&str>)> = vec![
        (
            Why::WillLaunch { kind: RunKind::Work, role: Some(w()), instance: Some(2) },
            vec!["worker-2"],
        ),
        (Why::WillLaunch { kind: RunKind::Merge, role: None, instance: None }, vec!["merge"]),
        (Why::Backlog, vec!["backlog"]),
        (Why::Proposal, vec!["proposal"]),
        (Why::Paused, vec!["paused"]),
        (Why::Merged { sha: "abc123".into() }, vec!["abc123"]),
        (Why::NothingToMerge, vec!["nothing to merge"]),
        (
            Why::Frozen {
                by: "lead".into(),
                reason: "two\nlines.".into(),
                until_cards: vec![2, 3],
                until_request: Some(4),
            },
            vec!["lead", "two lines", "cards 2, 3", "request 4"],
        ),
        (
            Why::Running { run: 7, kind: RunKind::Review, who: "qc-1".into(), since: at },
            vec!["qc-1", shown],
        ),
        (Why::AwaitingAnswer { request: 4 }, vec!["request 4"]),
        (Why::NoAssignee, vec!["assignee"]),
        (Why::AssigneeActs { who: "user".into() }, vec!["user"]),
        (Why::RoleUnknown { role: w() }, vec!["worker"]),
        (Why::RoleInactive { role: w() }, vec!["worker"]),
        (Why::NoReviewer, vec!["reviewer"]),
        (Why::NoIndependentReviewer { author_harness: h() }, vec!["claude"]),
        (Why::ReviewerActs { who: "lead".into() }, vec!["lead"]),
        (
            Why::HarnessUnavailable { harness: h(), reason: None, detail: "not found".into() },
            vec!["claude", "not found"],
        ),
        (
            Why::HarnessSuspended {
                harness: h(),
                cause: EndCause::HarnessLimit,
                since: at,
                next_trial_at: at,
            },
            vec!["claude", "usage limit", shown],
        ),
        (Why::SandboxUnavailable { detail: "no bwrap".into() }, vec!["no bwrap"]),
        (Why::NetworkRule { role: w(), harness: h() }, vec!["worker", "claude"]),
        (Why::RoleAtCap { role: w(), cap: 2 }, vec!["worker", "2"]),
        (Why::BoardAtCap { cap: 3, ahead: vec![5] }, vec!["3", "card 5"]),
        (Why::RetryScheduled { at, after: EndCause::Timeout }, vec![shown, "time limit"]),
        (Why::AlreadyRan { run: 7, cause: EndCause::NoDelivery }, vec!["run 7", "delivering"]),
        (Why::ReworkCapReached { rounds: 3 }, vec!["3 times"]),
        (Why::AwaitingValidation { approved_by: "qc-1".into(), delegation: false }, vec!["qc-1"]),
        (Why::MergeQueued { behind: 2 }, vec!["card 2"]),
        (Why::ProjectNotReady { detail: "not a repository".into() }, vec!["not a repository"]),
        (
            Why::AwaitingPullRequest {
                url: "https://forge.invalid/pull/1".into(),
                detail: Some("in conflict".into()),
                reason: None,
            },
            vec!["https://forge.invalid/pull/1", "in conflict"],
        ),
    ];
    let one_sentence = |s: &str| {
        assert!(s.ends_with('.') && s.len() > 1, "{s}");
        assert!(!s.contains('\n') && !s.contains(". "), "{s}");
    };
    for (reason, names) in &cases {
        let sentence = reason.sentence();
        one_sentence(&sentence);
        for name in names {
            assert!(sentence.contains(name), "{sentence} does not name {name}");
        }
    }
    // No variant is left out of the cases.
    let refusal = serde_json::from_str::<Why>(r#"{"code":"?"}"#).unwrap_err().to_string();
    let all: Vec<&str> =
        refusal.split_once("expected").unwrap().1.split('`').skip(1).step_by(2).collect();
    for name in all {
        assert!(cases.iter().any(|(reason, _)| code(reason) == name), "{name} has no case");
    }
    let causes = serde_json::from_str::<EndCause>("\"?\"").unwrap_err().to_string();
    let causes = causes.split_once("expected").unwrap().1.split('`').skip(1).step_by(2);
    for name in causes {
        let cause: EndCause = serde_json::from_value(name.into()).unwrap();
        one_sentence(cause.sentence());
    }
}

#[test]
fn t22_a_merge_needs_the_sandbox_whatever_the_roles_say() {
    let mut s = snapshot(vec![done(1)]);
    s.sandbox = SandboxState { ok: false, detail: "no bwrap".into() };
    for off in [false, true] {
        if off {
            s.roles.iter_mut().for_each(|r| r.sandbox = SandboxMode::Off);
        }
        assert_eq!(plan(&s).launches, Vec::new());
        assert_eq!(why(&s, 1), Why::SandboxUnavailable { detail: "no bwrap".into() });
    }
    s.sandbox.ok = true;
    assert_eq!(launched(&plan(&s)), vec![1]);
}

#[test]
fn t22_a_role_without_sandbox_runs_without_one() {
    let mut s = snapshot(vec![facts(1, Status::Todo)]);
    s.sandbox.ok = false;
    s.roles[0].sandbox = SandboxMode::Off;
    assert!(!plan(&s).launches[0].sandboxed);
}

#[test]
fn t20_the_reason_of_an_approved_card_says_whether_the_lead_may_validate_it() {
    let approved = |change: &dyn Fn(&mut CardFacts)| {
        let mut f = facts(1, Status::Review);
        f.card.review_state = Some(ReviewState::Approved);
        f.card.reviewed_by = Some("qc-1".into());
        f.card.reviewed_harness = Some("claude".into());
        change(&mut f);
        f
    };
    let delegation = |why: Why| match why {
        Why::AwaitingValidation { delegation, .. } => delegation,
        other => panic!("not to validate: {other:?}"),
    };
    // A card a review role approved.
    assert!(delegation(held(approved(&|_| {}), |_| {})));
    // False with the setting on: the lead is the assignee, the lead approved it, the approval is
    // not independent (`require`, the author's own harness).
    assert!(!delegation(held(approved(&|f| f.card.assignee = Some("lead".into())), |_| {})));
    assert!(!delegation(held(approved(&|f| f.card.reviewed_by = Some("lead".into())), |_| {})));
    let same = approved(&|f| f.author_harness = Some("claude".into()));
    assert!(!delegation(held(same, |s| s.settings.cross_harness = CrossHarness::Require)));
    // The setting off.
    assert!(!delegation(held(approved(&|_| {}), |s| s.settings.delegation = false)));
    // A frozen approved card, one with an active run: neither is to validate.
    let frozen = approved(&|f| {
        f.card.frozen = Some(Freeze {
            by: "user".into(),
            reason: "wait".into(),
            until_cards: vec![],
            until_request: None,
            since: NOW,
        })
    });
    assert!(matches!(held(frozen, |_| {}), Why::Frozen { .. }));
    let mut busy = snapshot(vec![approved(&|_| {})]);
    busy.active = vec![running(7, 1, RunKind::Review, "qc", 1)];
    assert!(matches!(plan(&busy).why[&1], Why::Running { .. }));
}

#[test]
fn t03_a_card_that_waits_for_its_pull_request_holds_nothing_up() {
    let mut waiting = done(1);
    waiting.card.validated_sha = Some("abc".into());
    waiting.card.pull_request = Some("https://forge.invalid/pull/1".into());
    waiting.pull_request_detail = Some("in conflict".into());
    let p = plan(&snapshot(vec![waiting, done(2)]));
    assert_eq!(
        p.why[&1],
        Why::AwaitingPullRequest {
            url: "https://forge.invalid/pull/1".into(),
            detail: Some("in conflict".into()),
            reason: None,
        }
    );
    assert_eq!(launched(&p), [2], "the next card of the project is not queued behind it");
}
