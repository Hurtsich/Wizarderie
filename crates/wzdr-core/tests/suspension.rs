//! A harness's suspension, derived from its last ended runs (plan §8.3).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use wzdr_core::dispatch::suspension;
use wzdr_core::model::{EndCause, RunKind};
use wzdr_core::snapshot::{HarnessState, RunBrief, Suspension};

const NOW: i64 = 1_800_000_000_000;
const SEC: i64 = 1_000;

/// A run that lived from `start` to `end`, in seconds after `NOW`.
fn run(id: i64, cause: EndCause, start: i64, end: i64) -> RunBrief {
    RunBrief {
        id,
        card: id,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("claude".into()),
        entry_seq: 1,
        session: None,
        started_at: NOW + start * SEC,
        ended_at: Some(NOW + end * SEC),
        cause: Some(cause),
        reset_at: None,
        trial: false,
    }
}

/// `recent` as the store gives it: newest first.
fn held(recent: Vec<RunBrief>, resumed_at: Option<i64>) -> Option<Suspension> {
    held_at(recent, resumed_at, 100_000)
}

/// The same, asked `now` seconds after `NOW`.
fn held_at(mut recent: Vec<RunBrief>, resumed_at: Option<i64>, now: i64) -> Option<Suspension> {
    recent.sort_by_key(|r| std::cmp::Reverse(r.ended_at));
    let h = HarnessState {
        id: "claude".into(),
        available: true,
        detail: String::new(),
        reason: None,
        needs_network: true,
        recent,
        resumed_at: resumed_at.map(|s| NOW + s * SEC),
    };
    suspension(&h, NOW + now * SEC)
}

use EndCause::{Blocked, ByHuman, Delivered, HarnessAuth, HarnessError, HarnessLimit};

fn errors(n: i64) -> Vec<RunBrief> {
    (1..=n).map(|i| run(i, HarnessError, 10 * i, 10 * i + 5)).collect()
}

#[test]
fn t10_what_suspends_and_what_lifts() {
    for cause in [HarnessAuth, HarnessLimit] {
        let s = held(vec![run(1, cause, 0, 10)], None).unwrap();
        assert_eq!((s.cause, s.since, s.losses), (cause, NOW + 10 * SEC, 1));
    }
    assert_eq!(held(errors(2), None), None);
    assert_eq!(held(errors(3), None).unwrap().losses, 3);
    assert_eq!(held(Vec::new(), None), None);
    // A refused permission is the card's trouble: any number of them suspends nothing.
    let refused = (1..=5).map(|i| run(i, Blocked, 10 * i, 10 * i + 5)).collect();
    assert_eq!(held(refused, None), None);

    let lost = || run(1, HarnessLimit, 0, 10);
    // Started after the loss: lifts it. Started before: proves nothing.
    assert_eq!(held(vec![lost(), run(2, Delivered, 11, 20)], None), None);
    assert!(held(vec![lost(), run(2, Delivered, 5, 20)], None).is_some());
    // A good run between errors cuts the series.
    let mut cut = errors(3);
    cut.push(run(9, Delivered, 16, 18));
    assert_eq!(held(cut, None), None);
    // A stopped run counts for nothing: it neither lifts nor cuts.
    assert!(held(vec![lost(), run(2, ByHuman, 11, 20)], None).is_some());
    let mut series = errors(3);
    series.push(run(9, ByHuman, 16, 18));
    assert_eq!(held(series, None).unwrap().losses, 3);
}

#[test]
fn t11_the_instant_of_the_next_trial() {
    let trial = |recent| held(recent, None).unwrap().next_trial_at;
    let auth = |n: i64| (1..=n).map(|i| run(i, HarnessAuth, i, i)).collect::<Vec<_>>();
    assert_eq!(trial(auth(1)), NOW + (1 + 600) * SEC);
    assert_eq!(trial(auth(2)), NOW + (2 + 1_200) * SEC);
    assert_eq!(trial(auth(3)), NOW + (3 + 2_400) * SEC);
    assert_eq!(trial(auth(4)), NOW + (4 + 3_600) * SEC);
    assert_eq!(trial(auth(40)), NOW + (40 + 3_600) * SEC);
    // Three errors are three losses: the back-off has already doubled twice.
    assert_eq!(trial(errors(3)), NOW + (35 + 2_400) * SEC);

    let mut limit = run(1, HarnessLimit, 0, 10);
    limit.reset_at = Some(NOW + 7_000 * SEC);
    // The same instant before the reset, within its margin and long after: it does not move.
    for now in [20, 7_001, 7_060, 100_000] {
        let s = held_at(vec![limit.clone()], None, now).unwrap();
        assert_eq!(s.next_trial_at, NOW + 7_060 * SEC, "asked at {now} s");
    }
    // A reset already past when the provider gave it is not believed.
    limit.reset_at = Some(NOW);
    assert_eq!(trial(vec![limit]), NOW + 610 * SEC);
}

#[test]
fn t13_the_user_lifts_a_suspension() {
    let lost = vec![run(1, HarnessAuth, 0, 10)];
    assert_eq!(held(lost.clone(), Some(11)), None);
    assert!(held(lost, Some(9)).is_some());
}
