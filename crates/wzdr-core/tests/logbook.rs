//! The frieze's data (plan §10.4).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;
use wzdr_core::logbook::{MAX_ITEMS, MarkKind, build};
use wzdr_core::model::{EndCause, Event, Outcome, Run, RunKind, Usage};

const H: i64 = 3_600_000;
const NOW: i64 = 1_800_000_000_000;

fn run(id: i64, started: i64, ended: Option<i64>) -> Run {
    Run {
        id,
        card_id: 1,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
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

fn event(id: i64, at: i64, kind: &str) -> Event {
    Event {
        id,
        at,
        actor: "user".into(),
        run_id: None,
        kind: kind.into(),
        project_id: Some(1),
        card_id: Some(1),
        data: json!({}),
    }
}

#[test]
fn t6_the_window_the_marks_and_the_ceiling() {
    let from = NOW - 24 * H;
    let runs = vec![
        // Started before the window and still running: a span with no end.
        run(1, from - 5 * H, None),
        // Ended before the window: absent.
        run(2, from - 9 * H, Some(from - 1)),
        // Inside, and a merge named `merge`.
        run(3, from + H, Some(from + 2 * H)),
        Run { kind: RunKind::Merge, role: None, instance: None, ..run(4, from + 3 * H, None) },
    ];
    let events = vec![
        event(1, from + H, "request.asked"),
        event(2, from + 2 * H, "request.answered"),
        event(3, from + 3 * H, "card.validated"),
        event(4, from + 4 * H, "card.merged"),
        event(5, from + 5 * H, "card.returned"),
        event(6, from + 6 * H, "card.commented"),
        event(7, from - H, "card.merged"),
    ];
    let book = build(&runs, &events, from, NOW);
    let got: Vec<_> = book.spans.iter().map(|s| (s.run, s.end.is_none(), s.who.as_str())).collect();
    assert_eq!(got, [(1, true, "worker-1"), (3, false, "worker-1"), (4, true, "merge")]);
    let kinds: Vec<MarkKind> = book.marks.iter().map(|m| m.kind).collect();
    assert_eq!(
        kinds,
        [
            MarkKind::Asked,
            MarkKind::Answered,
            MarkKind::Validated,
            MarkKind::Merged,
            MarkKind::Returned
        ]
    );
    assert!(!book.truncated);
    assert_eq!((book.from, book.to), (from, NOW));

    // Beyond the ceiling the oldest go.
    let many: Vec<Run> =
        (1..=MAX_ITEMS as i64 + 3).map(|i| run(i, from + i, Some(from + i))).collect();
    let book = build(&many, &[], from, NOW);
    assert!(book.truncated);
    assert_eq!(book.spans.len(), MAX_ITEMS);
    assert_eq!(book.spans[0].run, 4);
    let marks: Vec<Event> =
        (1..=MAX_ITEMS as i64 + 1).map(|i| event(i, from + i, "card.merged")).collect();
    let book = build(&[], &marks, from, NOW);
    assert!(book.truncated);
    assert_eq!(book.marks.len(), MAX_ITEMS);
    assert_eq!(book.marks[0].at, from + 2);
}
