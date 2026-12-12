//! What waits for the user, the sessions at work and the answers given (plan §10). Each is a pure
//! function of the board as the dispatcher sees it: a route serves the result, the command line prints
//! the same, the page computes none of it (GC21).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::model::{
    Card, CardId, EventId, Mention, Request, Run, RunId, RunKind, Status, Timestamp,
};
use crate::snapshot::Why;

/// Answers applied in the last this-many days are still shown as given.
pub const ANSWERS_DAYS: i64 = 7;
/// Answers shown on the home page.
pub const ANSWERS_SHOWN: usize = 10;

const DAY_MS: i64 = 86_400_000;

/// A card as a line of a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CardLine {
    #[schema(value_type = i64)]
    pub id: CardId,
    pub title: String,
    pub status: Status,
    /// When the card entered its column.
    #[schema(value_type = i64)]
    pub since: Timestamp,
    /// The card this one is a gesture for.
    #[schema(value_type = Option<i64>)]
    pub gesture_for: Option<CardId>,
}

/// A card to validate: `lead_validates` is the reason's `delegation` — the lead may validate **this
/// card** (plan §10.1) —, copied, never computed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Validation {
    pub card: CardLine,
    pub approved_by: String,
    pub lead_validates: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Awaiting {
    pub requests: Vec<Request>,
    pub validations: Vec<Validation>,
    pub reviews: Vec<CardLine>,
    pub gestures: Vec<CardLine>,
    pub mentions: Vec<Mention>,
}

/// One active run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Session {
    #[schema(value_type = i64)]
    pub run: RunId,
    #[schema(value_type = i64)]
    pub card: CardId,
    pub title: String,
    pub kind: RunKind,
    /// `<role>-<instance>`, or `merge`.
    pub who: String,
    pub harness: Option<String>,
    #[schema(value_type = i64)]
    pub since: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Home {
    pub awaiting: Awaiting,
    pub count: u32,
    pub answers: Vec<Request>,
    pub sessions: Vec<Session>,
    #[schema(value_type = i64)]
    pub last_event: EventId,
}

fn line(card: &Card) -> CardLine {
    CardLine {
        id: card.id,
        title: card.title.clone(),
        status: card.status,
        since: card.entered_at,
        gesture_for: card.gesture_for,
    }
}

/// What waits for the user. `cards` is the board's cards (the snapshot holds none archived), `why` their
/// reasons, `requests` the requests to show, `mentions` the unread mentions.
pub fn awaiting(
    cards: &[Card],
    why: &BTreeMap<CardId, Why>,
    requests: &[Request],
    mentions: &[Mention],
) -> Awaiting {
    let live = |id: CardId| cards.iter().any(|c| c.id == id && c.archived_at.is_none());
    let mut open: Vec<Request> = requests
        .iter()
        .filter(|r| r.answered_at.is_none() && r.withdrawn_at.is_none() && live(r.card_id))
        .cloned()
        .collect();
    open.sort_by_key(|r| (r.asked_at, r.id));

    let mut ordered: Vec<&Card> = cards.iter().filter(|c| c.archived_at.is_none()).collect();
    ordered.sort_by_key(|c| (c.entered_at, c.id));
    let mut validations = Vec::new();
    let mut reviews = Vec::new();
    let mut gestures = Vec::new();
    // One list at most for a card: to validate, then to review, then gestures — the reason is one.
    for card in ordered {
        match why.get(&card.id) {
            Some(Why::AwaitingValidation { approved_by, delegation }) => {
                validations.push(Validation {
                    card: line(card),
                    approved_by: approved_by.clone(),
                    lead_validates: *delegation,
                });
            }
            Some(Why::ReviewerActs { who }) if who == "user" => reviews.push(line(card)),
            Some(Why::AssigneeActs { who }) if who == "user" => gestures.push(line(card)),
            _ => {}
        }
    }
    let mut mentions = mentions.to_vec();
    mentions.sort_by_key(|m| std::cmp::Reverse((m.created_at, m.id)));
    Awaiting { requests: open, validations, reviews, gestures, mentions }
}

/// The number the page's first line and the navigation show: the requests, the cards to validate that
/// the lead may not, the cards to review, the gestures, and the cards with an unread mention. A card the
/// lead may validate is listed and not counted: it waits for the lead.
pub fn count(awaiting: &Awaiting) -> u32 {
    let validations = awaiting.validations.iter().filter(|v| !v.lead_validates).count();
    let mentioned: BTreeSet<CardId> = awaiting.mentions.iter().map(|m| m.card_id).collect();
    let total = awaiting.requests.len()
        + validations
        + awaiting.reviews.len()
        + awaiting.gestures.len()
        + mentioned.len();
    u32::try_from(total).unwrap_or(u32::MAX)
}

/// The answers not applied yet, then those applied in the last `ANSWERS_DAYS` days, newest first,
/// `ANSWERS_SHOWN` at most.
pub fn answers(requests: &[Request], now: Timestamp) -> Vec<Request> {
    let since = now - ANSWERS_DAYS * DAY_MS;
    let answered =
        || requests.iter().filter(|r| r.answered_at.is_some() && r.withdrawn_at.is_none());
    let mut waiting: Vec<&Request> = answered().filter(|r| r.applied_at.is_none()).collect();
    waiting.sort_by_key(|r| std::cmp::Reverse((r.answered_at, r.id)));
    let mut applied: Vec<&Request> =
        answered().filter(|r| r.applied_at.is_some_and(|at| at >= since)).collect();
    applied.sort_by_key(|r| std::cmp::Reverse((r.applied_at, r.id)));
    waiting.into_iter().chain(applied).take(ANSWERS_SHOWN).cloned().collect()
}

/// One line for each active run — work first, then reviews, then merges, oldest first. Read from the
/// runs, never from an assignment.
pub fn sessions(runs: &[Run], cards: &[Card]) -> Vec<Session> {
    let rank = |kind: RunKind| match kind {
        RunKind::Work => 0,
        RunKind::Review => 1,
        RunKind::Merge => 2,
    };
    let mut active: Vec<&Run> = runs.iter().filter(|r| r.ended_at.is_none()).collect();
    active.sort_by_key(|r| (rank(r.kind), r.started_at, r.id));
    active
        .into_iter()
        .map(|run| Session {
            run: run.id,
            card: run.card_id,
            title: cards
                .iter()
                .find(|c| c.id == run.card_id)
                .map(|c| c.title.clone())
                .unwrap_or_default(),
            kind: run.kind,
            who: who(run),
            harness: run.harness.clone(),
            since: run.started_at,
        })
        .collect()
}

/// `<role>-<instance>`, or `merge`: the label a run goes by.
pub(crate) fn who(run: &Run) -> String {
    match (run.kind, &run.role, run.instance) {
        (RunKind::Merge, ..) => "merge".into(),
        (_, Some(role), Some(instance)) => format!("{role}-{instance}"),
        (_, Some(role), None) => role.clone(),
        _ => "agent".into(),
    }
}

/// What `wzdr awaiting` prints: one line for each thing that waits, then what the lead may validate.
pub fn lines(home: &Home) -> Vec<String> {
    let a = &home.awaiting;
    let mut out = Vec::new();
    for r in &a.requests {
        out.push(format!("request {} (card {}) from {}: {}", r.id, r.card_id, r.asked_by, r.text));
    }
    for v in a.validations.iter().filter(|v| !v.lead_validates) {
        out.push(format!(
            "to validate: card {} {} (approved by {})",
            v.card.id, v.card.title, v.approved_by
        ));
    }
    for c in &a.reviews {
        out.push(format!("to review: card {} {}", c.id, c.title));
    }
    for c in &a.gestures {
        let of = c.gesture_for.map(|id| format!(" (for card {id})")).unwrap_or_default();
        out.push(format!("gesture: card {} {}{of}", c.id, c.title));
    }
    for m in &a.mentions {
        out.push(format!("mention on card {} by {}: {}", m.card_id, m.author, m.excerpt));
    }
    for v in a.validations.iter().filter(|v| v.lead_validates) {
        out.push(format!(
            "the lead may validate: card {} {} (approved by {})",
            v.card.id, v.card.title, v.approved_by
        ));
    }
    if out.is_empty() {
        out.push("nothing waits for you".into());
    } else {
        out.insert(0, format!("{} waiting for you", home.count));
    }
    out
}
