//! The frieze of a window of time: the runs as spans, the instants worth a sign as marks (plan §10.4).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::home::who;
use crate::model::{CardId, EndCause, Event, Outcome, Run, RunId, RunKind, Timestamp};

/// The windows the page offers, in hours.
pub const WINDOWS_HOURS: [u32; 3] = [12, 24, 72];
/// Spans and marks a window holds at most; beyond, the oldest are dropped.
pub const MAX_ITEMS: usize = 2_000;

/// The kinds of event that make a mark.
pub const MARK_EVENTS: [&str; 5] =
    ["request.asked", "request.answered", "card.validated", "card.merged", "card.returned"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Span {
    #[schema(value_type = i64)]
    pub run: RunId,
    #[schema(value_type = i64)]
    pub card: CardId,
    pub kind: RunKind,
    /// `<role>-<instance>`, or `merge`.
    pub who: String,
    #[schema(value_type = i64)]
    pub start: Timestamp,
    /// None while it runs.
    #[schema(value_type = Option<i64>)]
    pub end: Option<Timestamp>,
    pub outcome: Option<Outcome>,
    pub cause: Option<EndCause>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    Asked,
    Answered,
    Validated,
    Merged,
    Returned,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Mark {
    #[schema(value_type = i64)]
    pub at: Timestamp,
    pub kind: MarkKind,
    #[schema(value_type = Option<i64>)]
    pub card: Option<CardId>,
    pub actor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Logbook {
    #[schema(value_type = i64)]
    pub from: Timestamp,
    #[schema(value_type = i64)]
    pub to: Timestamp,
    pub spans: Vec<Span>,
    pub marks: Vec<Mark>,
    /// The oldest items were dropped: the window held more than `MAX_ITEMS`.
    pub truncated: bool,
}

fn mark_kind(kind: &str) -> Option<MarkKind> {
    Some(match kind {
        "request.asked" => MarkKind::Asked,
        "request.answered" => MarkKind::Answered,
        "card.validated" => MarkKind::Validated,
        "card.merged" => MarkKind::Merged,
        "card.returned" => MarkKind::Returned,
        _ => return None,
    })
}

/// The window `[from, to]`: the runs that overlap it (started before its end, not ended before its
/// start), the events of the five kinds that make a mark, both oldest first.
pub fn build(runs: &[Run], events: &[Event], from: Timestamp, to: Timestamp) -> Logbook {
    let mut spans: Vec<Span> = runs
        .iter()
        .filter(|r| r.started_at <= to && r.ended_at.is_none_or(|end| end >= from))
        .map(|r| Span {
            run: r.id,
            card: r.card_id,
            kind: r.kind,
            who: who(r),
            start: r.started_at,
            end: r.ended_at,
            outcome: r.outcome,
            cause: r.cause,
        })
        .collect();
    spans.sort_by_key(|s| (s.start, s.run));
    let mut marks: Vec<Mark> = events
        .iter()
        .filter(|e| e.at >= from && e.at <= to)
        .filter_map(|e| {
            Some(Mark {
                at: e.at,
                kind: mark_kind(&e.kind)?,
                card: e.card_id,
                actor: e.actor.clone(),
            })
        })
        .collect();
    marks.sort_by_key(|m| m.at);
    let truncated = spans.len() > MAX_ITEMS || marks.len() > MAX_ITEMS;
    // The oldest go.
    spans.drain(..spans.len().saturating_sub(MAX_ITEMS));
    marks.drain(..marks.len().saturating_sub(MAX_ITEMS));
    Logbook { from, to, spans, marks, truncated }
}
