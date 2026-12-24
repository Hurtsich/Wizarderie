//! The five projections of the operations pages (plan I4 §8), numbered as the card's tests. The
//! tests 3 and 10 to 13 are the store's.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use wzdr_core::dispatch::plan;
use wzdr_core::model::{
    Card, Duty, EndCause, Network, Priority, Request, RequestKind, Role, Run, RunKind, SandboxMode,
    Settings, Status, Usage,
};
use wzdr_core::ops::*;
use wzdr_core::ports::{HarnessInfo, HarnessReason};
use wzdr_core::snapshot::{CardFacts, HarnessState, RunBrief, SandboxState, Snapshot, Why};

const NOW: i64 = 1_800_000_000_000;
const SEC: i64 = 1_000;
const HOUR: i64 = 3_600 * SEC;
const DAY: i64 = 24 * HOUR;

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

fn card(id: i64, status: Status) -> Card {
    Card {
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
        entered_at: NOW - HOUR,
        rework_rounds: 0,
        merged_sha: None,
        merged_at: None,
        created_by: "user".into(),
        created_at: NOW - DAY,
        updated_at: NOW,
        archived_at: None,
        repo: None,
    }
}

fn facts(id: i64, status: Status) -> CardFacts {
    CardFacts {
        pull_request_detail: None,
        pull_request_reason: None,
        card: card(id, status),
        runs: Vec::new(),
        open_request: None,
        author_harness: None,
        project_problem: None,
    }
}

/// An ended work run of `card`, in its first entry.
fn brief(id: i64, card: i64, cause: EndCause, ended_at: i64) -> RunBrief {
    RunBrief {
        id,
        card,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("claude".into()),
        entry_seq: 1,
        session: Some(format!("session-{id}")),
        started_at: ended_at - SEC,
        ended_at: Some(ended_at),
        cause: Some(cause),
        reset_at: None,
        trial: false,
    }
}

fn harness(id: &str, recent: Vec<RunBrief>) -> HarnessState {
    HarnessState {
        id: id.into(),
        available: true,
        detail: format!("{id} is ready"),
        reason: None,
        needs_network: false,
        recent,
        resumed_at: None,
    }
}

/// A healthy board of one harness, with no card.
fn board() -> Snapshot {
    Snapshot {
        now: NOW,
        settings: Settings::default(),
        roles: vec![role("worker", Duty::Work, "claude")],
        cards: Vec::new(),
        active: Vec::new(),
        harnesses: vec![harness("claude", Vec::new())],
        sandbox: SandboxState { ok: true, detail: String::new() },
    }
}

fn window(harness: &str, name: &str) -> QuotaWindow {
    QuotaWindow {
        harness: harness.into(),
        name: name.into(),
        label: None,
        used: Some(0.5),
        reset_at: Some(NOW + HOUR),
        status: Some("allowed".into()),
        source: QuotaSource::Stream,
        read_at: NOW - SEC,
    }
}

#[test]
fn t02_a_reading_is_kept_when_it_says_something_new() {
    let known = window("claude", "five_hour");
    let same = QuotaReading {
        name: known.name.clone(),
        label: None,
        used: known.used,
        reset_at: known.reset_at,
        status: known.status.clone(),
    };
    let with_used = |used| QuotaReading { used, ..same.clone() };
    let table = [
        ("the first reading", None, same.clone(), true),
        ("the same again", Some(&known), same.clone(), false),
        ("half a step up", Some(&known), with_used(Some(0.5 + QUOTA_STEP / 2.0)), false),
        ("a step up", Some(&known), with_used(Some(0.5 + QUOTA_STEP)), true),
        ("a step down", Some(&known), with_used(Some(0.5 - QUOTA_STEP)), true),
        (
            "another status",
            Some(&known),
            QuotaReading { status: Some("rejected".into()), ..same.clone() },
            true,
        ),
        (
            "a window that reset",
            Some(&known),
            QuotaReading { reset_at: Some(NOW + 6 * HOUR), ..same.clone() },
            true,
        ),
        ("used given then missing", Some(&known), with_used(None), true),
    ];
    for (what, known, reading, kept) in table {
        assert_eq!(quota_changed(known, &reading), kept, "{what}");
    }
    let unknown = QuotaWindow { used: None, ..known.clone() };
    assert!(!quota_changed(Some(&unknown), &with_used(None)), "still not told");
    assert!(quota_changed(Some(&unknown), &with_used(Some(0.0))), "told at last");
    // 0.15 − 0.14 is a hair short of 0.01 in floating point: a point all the same.
    let before = QuotaWindow { used: Some(0.14), ..known.clone() };
    assert!(quota_changed(Some(&before), &with_used(Some(0.15))));
}

fn open(snapshot: &Snapshot, windows: &[QuotaWindow]) -> Vec<Incident> {
    incidents(snapshot, &plan(snapshot), windows, &[], &ran_everywhere(snapshot)).open
}

/// Every harness of the picture has had a run: what an unavailable one needs to be an incident.
fn ran_everywhere(snapshot: &Snapshot) -> BTreeSet<String> {
    snapshot.roles.iter().map(|r| r.harness.clone()).collect()
}

fn kinds(found: &[Incident]) -> Vec<IncidentKind> {
    found.iter().map(|i| i.kind).collect()
}

#[test]
fn t04_a_card_that_waits_after_a_failure_until_it_is_relaunched() {
    let mut s = board();
    let mut f = facts(1, Status::InProgress);
    f.runs = vec![brief(7, 1, EndCause::Blocked, NOW - SEC)];
    s.cards = vec![f];
    let found = open(&s, &[]);
    assert_eq!(kinds(&found), [IncidentKind::RunFailed]);
    let incident = &found[0];
    assert_eq!((incident.card, incident.run), (Some(1), Some(7)));
    assert_eq!(incident.cause, Some(EndCause::Blocked));
    assert_eq!(incident.since, Some(NOW - SEC));
    assert_eq!(incident.why, Some(Why::AlreadyRan { run: 7, cause: EndCause::Blocked }));

    // Relaunched: a new entry, which the old run does not answer.
    s.cards[0].card.entry_seq = 2;
    assert!(open(&s, &[]).is_empty());
}

#[test]
fn t04_a_card_at_the_cap_of_its_reworks() {
    let mut s = board();
    s.cards = vec![facts(1, Status::InProgress)];
    s.cards[0].card.rework_rounds = 9;
    let found = open(&s, &[]);
    assert_eq!(kinds(&found), [IncidentKind::ReworkCap]);
    assert_eq!((found[0].card, found[0].since), (Some(1), Some(NOW - HOUR)));
    s.cards[0].card.rework_rounds = 0;
    assert!(open(&s, &[]).is_empty());
}

#[test]
fn t04_a_project_that_is_not_ready_is_said_once() {
    let mut s = board();
    s.cards = vec![facts(1, Status::Todo), facts(2, Status::Todo), facts(3, Status::Todo)];
    for f in &mut s.cards {
        f.project_problem = Some("no branch `main`".into());
    }
    s.cards[2].card.project_id = 2;
    let found = open(&s, &[]);
    assert_eq!(kinds(&found), [IncidentKind::ProjectNotReady; 2], "one a project");
    assert_eq!(found[0].detail.as_deref(), Some("no branch `main`"));
    for f in &mut s.cards {
        f.project_problem = None;
    }
    assert!(open(&s, &[]).is_empty());
}

#[test]
fn t04_a_harness_of_an_active_role_that_is_not_available() {
    let mut s = board();
    s.harnesses[0].available = false;
    s.harnesses[0].detail = "not logged in".into();
    let found = open(&s, &[]);
    assert_eq!(kinds(&found), [IncidentKind::HarnessUnavailable]);
    assert_eq!(found[0].harness.as_deref(), Some("claude"));
    assert_eq!(found[0].detail.as_deref(), Some("not logged in"));
    // No active role runs on it: nobody waits for it.
    s.roles[0].active = false;
    assert!(open(&s, &[]).is_empty());
    s.roles[0].active = true;
    // Logged in again.
    s.harnesses[0].available = true;
    assert!(open(&s, &[]).is_empty());
    // A role on a harness the engine does not know.
    s.harnesses.clear();
    assert_eq!(kinds(&open(&s, &[])), [IncidentKind::HarnessUnavailable]);
}

#[test]
fn t04_a_window_that_refuses_until_it_resets() {
    let mut s = board();
    let mut refused = window("claude", "five_hour");
    refused.status = Some("rejected".into());
    let found = open(&s, &[refused.clone()]);
    assert_eq!(kinds(&found), [IncidentKind::LimitReached]);
    assert_eq!(found[0].until, Some(NOW + HOUR));
    assert_eq!(found[0].detail.as_deref(), Some("rejected"));

    s.now = NOW + HOUR;
    assert!(open(&s, &[refused]).is_empty(), "the window reset");
    s.now = NOW;
    let mut warned = window("claude", "five_hour");
    warned.status = Some("allowed_warning".into());
    assert!(open(&s, &[warned]).is_empty());
}

#[test]
fn t04_a_harness_held_until_the_user_lifts_it() {
    let mut s = board();
    s.harnesses[0].recent = vec![brief(7, 1, EndCause::HarnessAuth, NOW - SEC)];
    let found = open(&s, &[]);
    assert_eq!(kinds(&found), [IncidentKind::HarnessSuspended]);
    assert_eq!(found[0].cause, Some(EndCause::HarnessAuth));
    assert_eq!(found[0].since, Some(NOW - SEC));
    assert!(found[0].until.is_some_and(|at| at > NOW), "the next trial");
    s.harnesses[0].resumed_at = Some(NOW);
    assert!(open(&s, &[]).is_empty());
}

#[test]
fn t04_a_sandbox_that_fails_its_self_test() {
    let mut s = board();
    s.sandbox = SandboxState { ok: false, detail: "no user namespace".into() };
    let found = open(&s, &[]);
    assert_eq!(kinds(&found), [IncidentKind::SandboxUnavailable]);
    assert_eq!(found[0].detail.as_deref(), Some("no user namespace"));
    s.roles[0].sandbox = SandboxMode::Off;
    assert!(open(&s, &[]).is_empty(), "no active role is sandboxed");
}

#[test]
fn t04_what_waits_by_itself_is_no_incident() {
    let mut s = board();
    let after = |id: i64, cause| {
        let mut f = facts(id, Status::InProgress);
        f.runs = vec![brief(id + 10, id, cause, NOW - SEC)];
        f
    };
    s.cards = vec![
        after(1, EndCause::Timeout),        // a retry is scheduled
        after(2, EndCause::ByHuman),        // stopped by a person
        after(3, EndCause::ServerShutdown), // stopped by the server
        facts(4, Status::Backlog),
        after(5, EndCause::Delivered), // it ran, and nothing failed
    ];
    assert!(matches!(plan(&s).why[&1], Why::RetryScheduled { .. }));
    assert!(matches!(plan(&s).why[&2], Why::AlreadyRan { .. }));
    assert!(open(&s, &[]).is_empty(), "{:?}", open(&s, &[]));
}

#[test]
fn t05_a_limit_is_one_incident_and_the_recent_are_the_counted_failures_of_a_week() {
    let mut s = board();
    let mut lost = brief(7, 1, EndCause::HarnessLimit, NOW - SEC);
    lost.reset_at = Some(NOW + 2 * HOUR);
    s.harnesses[0].recent = vec![lost];
    let mut refused = window("claude", "five_hour");
    refused.status = Some("rejected".into());
    for windows in [vec![], vec![refused]] {
        let found = open(&s, &windows);
        assert_eq!(kinds(&found), [IncidentKind::LimitReached], "{windows:?}");
        assert_eq!(found[0].harness.as_deref(), Some("claude"));
        assert!(found[0].until.is_some_and(|at| at >= NOW + 2 * HOUR));
    }

    let week = INCIDENT_DAYS * DAY;
    let mut ended: Vec<RunBrief> =
        (1..=60).map(|i| brief(i, i, EndCause::Blocked, NOW - i * HOUR)).collect();
    ended.push(brief(101, 1, EndCause::HarnessLimit, NOW - SEC)); // not counted
    ended.push(brief(102, 1, EndCause::HarnessAuth, NOW - SEC)); // not counted
    ended.push(brief(103, 1, EndCause::ServerShutdown, NOW - SEC)); // stopped
    ended.push(brief(104, 1, EndCause::ByHuman, NOW - SEC)); // stopped
    ended.push(brief(105, 1, EndCause::Delivered, NOW - SEC)); // succeeded
    ended.reverse();
    let recent = incidents(&s, &plan(&s), &[], &ended, &BTreeSet::new()).recent;
    assert_eq!(recent.len(), MAX_RECENT);
    assert_eq!(recent.iter().map(|r| r.id).collect::<Vec<_>>(), (1..=50).collect::<Vec<_>>());

    let edge = [
        brief(1, 1, EndCause::Blocked, NOW - week),
        brief(2, 1, EndCause::Blocked, NOW - week - 1),
    ];
    let recent = incidents(&s, &plan(&s), &[], &edge, &BTreeSet::new()).recent;
    assert_eq!(recent.iter().map(|r| r.id).collect::<Vec<_>>(), [1]);
}

fn run(id: i64, card: i64, kind: RunKind, started_at: i64, ended_at: Option<i64>) -> Run {
    let merge = kind == RunKind::Merge;
    Run {
        id,
        card_id: card,
        kind,
        role: (!merge).then(|| "worker".into()),
        instance: (!merge).then_some(1),
        harness: (!merge).then(|| "claude".into()),
        entry_seq: 1,
        session: None,
        resumed_from: None,
        sandboxed: true,
        trial: false,
        started_at,
        ended_at,
        outcome: None,
        cause: ended_at.map(|_| EndCause::Delivered),
        note: None,
        verify: None,
        reset_at: None,
        head_sha: None,
        usage: Usage::default(),
    }
}

#[test]
fn t06_consumption_sums_what_was_given_and_says_what_was_not() {
    let midnight = NOW.div_euclid(DAY) * DAY;
    let spent = |id, started_at, cost_usd| {
        let mut r = run(id, id, RunKind::Work, started_at, Some(started_at + SEC));
        r.usage = Usage {
            input_tokens: 10,
            output_tokens: 20,
            cache_read_tokens: 30,
            cache_write_tokens: 40,
            cost_usd,
        };
        r
    };
    let mut late = spent(3, midnight + 60 * SEC, None);
    late.ended_at = None; // still at work: counted in its start's day
    let mut hermes = spent(4, midnight, None);
    hermes.harness = Some("hermes".into());
    hermes.role = Some("researcher".into());
    let mut merge = spent(5, midnight, Some(100.0));
    merge.kind = RunKind::Merge;
    merge.harness = None;
    let runs = [
        spent(1, midnight - 60 * SEC, Some(0.25)),
        spent(2, midnight - 60 * SEC, Some(0.5)),
        late,
        hermes,
        merge,
        spent(6, midnight - 2 * DAY, Some(100.0)), // before the period
        spent(7, midnight + HOUR, Some(100.0)),    // at its end: out
    ];
    let windows = [window("claude", "five_hour"), window("agy", "weekly")];
    let found = consumption(&runs, &windows, midnight - DAY, midnight + HOUR, true);
    assert!(found.truncated);
    assert!(!consumption(&runs, &windows, midnight - DAY, midnight + HOUR, false).truncated);

    let names: Vec<&str> = found.harnesses.iter().map(|h| h.harness.as_str()).collect();
    assert_eq!(names, ["agy", "claude", "hermes"]);
    let [agy, claude, hermes] = &found.harnesses[..] else { panic!() };
    assert_eq!((agy.total.runs, agy.total.cost_usd, agy.windows.len()), (0, None, 1));
    assert_eq!(claude.total.runs, 3);
    assert_eq!(claude.total.cost_usd, Some(0.75));
    assert_eq!(claude.total.runs_without_cost, 1);
    let t = &claude.total;
    assert_eq!(
        (t.input_tokens, t.output_tokens, t.cache_read_tokens, t.cache_write_tokens),
        (30, 60, 90, 120)
    );
    assert_eq!(claude.windows, [window("claude", "five_hour")]);
    assert_eq!((hermes.total.cost_usd, hermes.total.runs_without_cost), (None, 1));

    let rows: Vec<_> = found
        .rows
        .iter()
        .map(|r| (r.harness.as_str(), r.role.as_deref(), r.day, r.sum.runs))
        .collect();
    assert_eq!(
        rows,
        [
            ("claude", Some("worker"), midnight - DAY, 2),
            ("claude", Some("worker"), midnight, 1),
            ("hermes", Some("researcher"), midnight, 1),
        ]
    );
}

fn request(id: i64, asked_at: i64, answered_at: Option<i64>) -> Request {
    Request {
        id,
        card_id: 1,
        kind: RequestKind::Decision,
        text: "which?".into(),
        form: Default::default(),
        asked_by: "worker-1".into(),
        run_id: None,
        asked_at,
        answer: None,
        answered_by: None,
        answered_at,
        withdrawn_at: None,
        applied_by: None,
        applied_at: None,
        applied_note: None,
    }
}

fn stats(count: u32, median: u64, p90: u64, max: u64) -> Stats {
    Stats { count, median_secs: Some(median), p90_secs: Some(p90), max_secs: Some(max) }
}

#[test]
fn t07_each_figure_of_performance() {
    let from = NOW - 7 * DAY;
    let at = |secs: i64| from + secs * SEC;
    let finished = |id, validated: Option<i64>, merged: Option<i64>| {
        let mut c = card(id, Status::Done);
        c.validated_at = validated.map(at);
        c.merged_at = merged.map(at);
        c
    };
    let cards = [
        // Two work runs: the cycle starts at the first.
        finished(1, Some(900), Some(1000)),
        // Reviewed twice by an agent, then validated by the user.
        finished(2, Some(2000), Some(2030)),
        // Validated, not merged yet.
        finished(3, Some(500), None),
        // Merged with no run at all.
        finished(4, None, Some(DAY / SEC + 5)),
    ];
    let failed = |mut r: Run| {
        r.cause = Some(EndCause::Timeout);
        r
    };
    let runs = [
        run(1, 1, RunKind::Work, at(100), Some(at(200))),
        run(2, 1, RunKind::Work, at(300), Some(at(400))),
        run(3, 2, RunKind::Work, at(1000), Some(at(1100))),
        run(4, 2, RunKind::Review, at(1110), Some(at(1200))),
        run(5, 2, RunKind::Work, at(1300), Some(at(1400))),
        run(6, 2, RunKind::Review, at(1430), Some(at(1500))),
        // It gave no verdict: not the review the validation waited after.
        failed(run(7, 2, RunKind::Review, at(1600), Some(at(1900)))),
        run(8, 3, RunKind::Work, at(10), Some(at(20))),
        run(9, 3, RunKind::Review, at(30), Some(at(100))),
        // A card that is neither merged nor validated, its review still at work.
        run(10, 5, RunKind::Work, from - 100 * SEC, Some(from - 50 * SEC)),
        run(11, 5, RunKind::Review, at(0), None),
        run(12, 2, RunKind::Merge, at(2000), Some(at(2030))),
    ];
    let requests = [
        request(1, at(0), Some(at(40))),
        request(2, at(0), None),
        request(3, from - 10 * DAY, Some(from - 1)),
    ];
    let p = performance(&cards, &runs, &requests, from, NOW, false);

    // Card 1: 100 → 1000; card 2: 1000 → 2030. Card 4 has no run.
    assert_eq!(p.cycle, stats(2, 900, 1030, 1030));
    // 10 (run 4), 30 (run 6), 200 (run 7), 10 (run 9), 50 (run 11).
    assert_eq!(p.review_wait, stats(5, 30, 200, 200));
    // Card 1 had no review; card 2: 1500 → 2000; card 3: 100 → 500.
    assert_eq!(p.validation_wait, stats(2, 400, 500, 500));
    assert_eq!(p.merge_wait, stats(2, 30, 100, 100));
    assert_eq!(p.answer_wait, stats(1, 40, 40, 40));
    let day = |n: i64| (from + n * DAY).div_euclid(DAY) * DAY;
    assert_eq!(
        p.merged_per_day,
        [DayCount { day: day(0), count: 2 }, DayCount { day: day(1), count: 1 }]
    );
    let lasted: Vec<_> = p.runs.iter().map(|r| (r.kind, r.harness.as_deref(), &r.stats)).collect();
    assert_eq!(lasted.len(), 3);
    // Work runs ended in the period: run 10 ended before it.
    assert_eq!(lasted[0], (RunKind::Work, Some("claude"), &stats(5, 100, 100, 100)));
    assert_eq!(lasted[1], (RunKind::Review, Some("claude"), &stats(4, 70, 300, 300)));
    assert_eq!(lasted[2], (RunKind::Merge, None, &stats(1, 30, 30, 30)));

    // Five known durations: the median is the third, the ninth decile and the maximum the last.
    let five: Vec<Request> =
        [50, 10, 40, 20, 30].iter().map(|s| request(*s, at(0), Some(at(*s)))).collect();
    let p = performance(&[], &[], &five, from, NOW, true);
    assert_eq!(p.answer_wait, stats(5, 30, 50, 50));
    assert_eq!(p.cycle, Stats::default(), "a count of 0 gives no figure");
    assert!(p.truncated);
}

fn info(id: &str, available: bool) -> HarnessInfo {
    HarnessInfo {
        id: id.into(),
        available,
        version: Some("1.0".into()),
        detail: format!("{id} probe"),
        reason: None,
        needs_network: false,
        suspension: None,
    }
}

fn healthy() -> DiagFacts {
    DiagFacts {
        now: NOW,
        version: "9.9.9".into(),
        schema: 8,
        started_at: NOW - HOUR,
        db_bytes: 100,
        wal_bytes: 100,
        first_event_at: Some(NOW - 10 * DAY),
        last_backup_at: Some(NOW - BACKUP_STALE_SECS * SEC),
        paused: false,
        last_tick_at: Some(NOW - 60 * SEC),
        tick_ms: 30_000,
        sandbox_backend: "bubblewrap".into(),
        sandbox: SandboxState { ok: true, detail: String::new() },
        git: Some("git version 2".into()),
        repos: vec![
            RepoFact {
                project: "demo".into(),
                name: None,
                path: "/srv/demo".into(),
                problem: None,
            },
            RepoFact {
                project: "demo".into(),
                name: Some("api".into()),
                path: "/srv/api".into(),
                problem: None,
            },
        ],
        harnesses: vec![info("claude", true)],
        roles: vec![role("worker", Duty::Work, "claude")],
        skills: vec![SkillFact { name: "a".into(), edited: true, newer: false, oversize: false }],
        lead_present: true,
        lead_armed: true,
    }
}

/// The check `id` after `change` on a healthy board: its state and the command it gives.
fn after(id: &str, change: impl FnOnce(&mut DiagFacts)) -> (CheckState, Option<String>) {
    let mut facts = healthy();
    change(&mut facts);
    let check = diagnostic(&facts).checks.into_iter().find(|c| c.id == id).unwrap();
    (check.state, check.fix)
}

const OK: (CheckState, Option<String>) = (CheckState::Ok, None);
const WARNING: (CheckState, Option<String>) = (CheckState::Warning, None);
const FAILING: (CheckState, Option<String>) = (CheckState::Failing, None);

fn warning_with(fix: &str) -> (CheckState, Option<String>) {
    (CheckState::Warning, Some(fix.into()))
}

#[test]
fn t08_a_healthy_board_is_ok_in_the_table_s_order() {
    let checks = diagnostic(&healthy()).checks;
    let ids: Vec<&str> = checks.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "server",
            "database",
            "backup",
            "dispatcher",
            "sandbox",
            "git",
            "repo:demo",
            "repo:demo/api",
            "harness:claude",
            "skills",
            "lead"
        ]
    );
    assert!(checks.iter().all(|c| c.state == CheckState::Ok && c.fix.is_none()), "{checks:?}");
    assert_eq!(checks[0].detail, "version 9.9.9, schema 8, running for 3600 s");
}

/// The checks after `change` on a healthy board, as the page reads them.
fn said(change: impl FnOnce(&mut DiagFacts)) -> serde_json::Value {
    let mut facts = healthy();
    change(&mut facts);
    serde_json::to_value(diagnostic(&facts).checks).unwrap()
}

/// The note of the check `id` in `said`: the detail as data, none when the detail is a value or the
/// machine's own words.
fn note_of(said: &serde_json::Value, id: &str) -> serde_json::Value {
    use serde_json::json;
    said.as_array().unwrap().iter().find(|check| check["id"] == json!(id)).unwrap()["note"].clone()
}

#[test]
fn t08_every_fixed_sentence_of_the_detail_is_also_data_for_a_page() {
    // A page that speaks another language says the note, not the server's English sentence; what is
    // a value or the machine's own words has no note, and the sentence stays for the CLI.
    let said = said(|_| {});
    assert_eq!(
        note_of(&said, "server"),
        serde_json::json!({"code": "server", "version": "9.9.9", "schema": 8, "running_secs": 3600})
    );
    assert_eq!(
        note_of(&said, "database"),
        serde_json::json!({"code": "database", "db_bytes": 100, "wal_bytes": 100})
    );
    assert_eq!(
        note_of(&said, "backup"),
        serde_json::json!({"code": "backup", "hours": BACKUP_STALE_SECS / 3600})
    );
    assert_eq!(note_of(&said, "dispatcher"), serde_json::json!({"code": "dispatcher_running"}));
    assert_eq!(
        note_of(&said, "skills"),
        serde_json::json!({"code": "skills", "installed": 1, "look_at": []})
    );
    assert_eq!(
        note_of(&said, "lead"),
        serde_json::json!({"code": "lead", "present": true, "watching": true})
    );
    for id in ["sandbox", "git", "repo:demo", "repo:demo/api", "harness:claude"] {
        assert_eq!(note_of(&said, id), serde_json::Value::Null, "{id}");
    }
}

#[test]
fn t08_a_sick_board_says_its_sentences_as_data_too() {
    use serde_json::json;
    assert_eq!(
        note_of(&said(|f| f.last_backup_at = None), "backup"),
        json!({"code": "backup", "hours": null})
    );
    assert_eq!(
        note_of(&said(|f| f.paused = true), "dispatcher"),
        json!({"code": "dispatcher_paused"})
    );
    assert_eq!(
        note_of(&said(|f| f.last_tick_at = Some(NOW - 61 * SEC)), "dispatcher"),
        json!({"code": "no_tick", "secs": 61})
    );
    assert_eq!(note_of(&said(|f| f.git = None), "git"), json!({"code": "git_silent"}));
    assert_eq!(
        note_of(&said(|f| f.lead_armed = false), "lead"),
        json!({"code": "lead", "present": true, "watching": false})
    );
    assert_eq!(
        note_of(&said(|f| f.lead_present = false), "lead"),
        json!({"code": "lead", "present": false, "watching": true})
    );
    assert_eq!(
        note_of(
            &said(|f| {
                f.skills.push(SkillFact {
                    name: "b".into(),
                    edited: true,
                    newer: true,
                    oversize: false,
                });
            }),
            "skills"
        ),
        json!({"code": "skills", "installed": 2, "look_at": ["b"]})
    );
    // A harness the probe names a reason for carries it, as the incidents page reads it; one whose
    // sentence is its own does not.
    let with_reason = said(|f| {
        f.harnesses[0].available = false;
        f.harnesses[0].reason = Some(HarnessReason::TooOld { needs: "1.0".into() });
    });
    assert_eq!(
        note_of(&with_reason, "harness:claude"),
        json!({"code": "harness", "reason": {"code": "too_old", "needs": "1.0"}})
    );
    assert_eq!(
        note_of(&said(|f| f.harnesses[0].available = false), "harness:claude"),
        serde_json::Value::Null
    );
    // The sandbox's own message is wrapped by the page, as the setup page wraps it.
    assert_eq!(
        note_of(&said(|f| f.sandbox.ok = false), "sandbox"),
        json!({"code": "sandbox_failure"})
    );
}

#[test]
fn t08_database() {
    assert_eq!(after("database", |_| {}), OK);
    // A board just made, or just upgraded, is all in the write-ahead file: that is no trouble.
    assert_eq!(after("database", |f| f.wal_bytes = WAL_QUIET_BYTES), OK);
    assert_eq!(after("database", |f| f.wal_bytes = WAL_QUIET_BYTES + 1), WARNING);
    // A large board may write as much as it holds.
    let large = |f: &mut DiagFacts, more: u64| {
        f.db_bytes = 2 * WAL_QUIET_BYTES;
        f.wal_bytes = f.db_bytes + more;
    };
    assert_eq!(after("database", |f| large(f, 0)), OK);
    assert_eq!(after("database", |f| large(f, 1)), WARNING);
}

#[test]
fn t08_backup() {
    let old = NOW - BACKUP_STALE_SECS * SEC - 1;
    let fix = warning_with("wzdr backup");
    assert_eq!(after("backup", |f| f.last_backup_at = Some(old)), fix);
    assert_eq!(after("backup", |f| f.last_backup_at = None), fix);
    // A board younger than a day with no backup.
    let young = |f: &mut DiagFacts| {
        f.last_backup_at = None;
        f.first_event_at = Some(NOW - DAY);
    };
    assert_eq!(after("backup", young), OK);
    let empty = |f: &mut DiagFacts| {
        f.last_backup_at = None;
        f.first_event_at = None;
    };
    assert_eq!(after("backup", empty), OK);
}

#[test]
fn t08_dispatcher() {
    let fix = warning_with("wzdr setting set dispatcher.paused off");
    assert_eq!(after("dispatcher", |f| f.paused = true), fix);
    assert_eq!(after("dispatcher", |f| f.last_tick_at = Some(NOW - 60 * SEC - 1)), FAILING);
    // No tick yet: counted from the server's start.
    assert_eq!(after("dispatcher", |f| f.last_tick_at = None), FAILING);
    let starting = |f: &mut DiagFacts| {
        f.last_tick_at = None;
        f.started_at = NOW - SEC;
    };
    assert_eq!(after("dispatcher", starting), OK);
}

#[test]
fn t08_sandbox_and_git() {
    assert_eq!(after("sandbox", |f| f.sandbox.ok = false), FAILING);
    assert_eq!(after("git", |f| f.git = None), FAILING);
}

#[test]
fn t08_repositories() {
    let broken = |f: &mut DiagFacts| f.repos[1].problem = Some("no branch `main`".into());
    assert_eq!(after("repo:demo/api", broken), FAILING);
    assert_eq!(after("repo:demo", broken), OK);
    assert_eq!(after("repo:demo", |f| f.repos[0].problem = Some("gone".into())), FAILING);
}

#[test]
fn t08_harness() {
    assert_eq!(after("harness:claude", |f| f.harnesses[0].available = false), FAILING);
    let unused = |f: &mut DiagFacts| {
        f.harnesses[0].available = false;
        f.roles[0].active = false;
    };
    assert_eq!(after("harness:claude", unused), WARNING);
    assert_eq!(after("harness:claude", |f| f.roles.clear()), OK);
}

#[test]
fn t08_skills() {
    let fix = warning_with("wzdr skills");
    assert_eq!(after("skills", |f| f.skills[0].newer = true), fix);
    assert_eq!(after("skills", |f| f.skills[0].oversize = true), fix);
    let replaced = |f: &mut DiagFacts| {
        f.skills[0].edited = false;
        f.skills[0].newer = true;
    };
    assert_eq!(after("skills", replaced), OK);
}

#[test]
fn t08_lead() {
    assert_eq!(after("lead", |f| f.lead_armed = false), WARNING);
    assert_eq!(after("lead", |f| f.lead_present = false), WARNING);
}

#[test]
fn t09_a_sheet_a_harness_with_its_active_roles_and_its_windows() {
    let mut idle = role("qc", Duty::Review, "claude");
    idle.active = false;
    let roles =
        [role("worker", Duty::Work, "claude"), role("researcher", Duty::Work, "claude"), idle];
    let caps = [HarnessCaps {
        id: "claude".into(),
        steer: "stdin".into(),
        resume: true,
        usage: true,
        login: Some("wzdr login claude".into()),
    }];
    let windows = [window("claude", "five_hour"), window("agy", "weekly")];
    let found = sheets(&[info("claude", true), info("hermes", false)], &caps, &roles, &windows);
    assert_eq!(found.len(), 2);
    let claude = &found[0];
    assert_eq!(claude.roles, ["worker", "researcher"]);
    assert_eq!(claude.windows, [window("claude", "five_hour")]);
    assert_eq!((claude.steer.as_str(), claude.resume, claude.usage), ("stdin", true, true));
    assert_eq!(claude.login.as_deref(), Some("wzdr login claude"));
    assert_eq!((claude.available, claude.version.as_deref()), (true, Some("1.0")));
    let hermes = &found[1];
    assert_eq!((hermes.id.as_str(), hermes.detail.as_str()), ("hermes", "hermes probe"));
    assert!(hermes.roles.is_empty() && hermes.windows.is_empty());
    assert_eq!(
        (hermes.steer.as_str(), hermes.resume, hermes.login.as_deref()),
        ("none", false, None)
    );
}

#[test]
fn a_harness_no_run_was_ever_started_on_is_a_step_of_the_installation_not_an_incident() {
    let mut s = board();
    s.harnesses[0].available = false;
    let never = incidents(&s, &plan(&s), &[], &[], &BTreeSet::new()).open;
    assert!(never.is_empty(), "{never:?}");
    // It ran once, and is logged out since: that is wrong now.
    let ran = BTreeSet::from(["claude".to_owned()]);
    let found = incidents(&s, &plan(&s), &[], &[], &ran).open;
    assert_eq!(kinds(&found), [IncidentKind::HarnessUnavailable]);
}

#[test]
fn day_of_groups_by_requested_timezone_offset() {
    let utc_midnight = 1_700_006_400_000_i64; // 2023-11-15T00:00:00Z
    let at = utc_midnight - 30 * 60_000; // 2023-11-14T23:30:00Z = 2023-11-15T00:30+01:00
    assert_eq!(day_of(at, 0), utc_midnight - 86_400_000);
    assert_eq!(day_of(at, 3_600_000), utc_midnight - 3_600_000);
}
