//! What the lead is told without being asked (plan §11.3).

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;

use crate::model::{
    Card, CardId, CauseClass, EndCause, Event, Outcome, Request, ReviewState, RunId, RunKind,
    Settings, Status, Timestamp,
};
use crate::notice::{Notice, NoticeKind};
use crate::rules::{MAX_REWORK, lead_may_validate};
use crate::snapshot::Why;
use crate::text::notice as say;

/// A run that ended on a trouble of its harness: several of them are one notice.
struct Loss<'a> {
    event: &'a Event,
    run: Option<RunId>,
    cause: EndCause,
    harness: Option<String>,
    next_trial_at: Option<Timestamp>,
}

/// The notices of the events after the lead's cursor, oldest first. `cards` and `why` are the
/// board as it is now; `authors` is the harness of each card's last work run, where it had one.
pub fn notices(
    events: &[Event],
    cards: &[Card],
    why: &BTreeMap<CardId, Why>,
    authors: &BTreeMap<CardId, String>,
    settings: &Settings,
) -> Vec<Notice> {
    let mut told = Told { notices: Vec::new() };
    let mut losses = Vec::new();
    for event in events.iter().filter(|e| e.actor != "lead") {
        let card = event.card_id.and_then(|id| cards.iter().find(|c| c.id == id));
        let reason = event.card_id.and_then(|id| why.get(&id));
        let run = number(event, "run").or(event.run_id);
        match event.kind.as_str() {
            "run.ended" => {
                let Some(cause) = field::<EndCause>(event, "cause") else { continue };
                let merge = field::<RunKind>(event, "kind") == Some(RunKind::Merge);
                match cause.class() {
                    // A merge's own defect returns the card, which says it.
                    CauseClass::Agent if !merge => {
                        let text = match event.data["note"].as_str() {
                            Some(note) if cause == EndCause::Blocked => say::run_blocked(run, note),
                            _ => say::run_failed(run, cause),
                        };
                        told.add(event, NoticeKind::RunFailed, run, text);
                    }
                    CauseClass::Machine if cause.outcome() == Outcome::Failed => {
                        // Told only once the retry is spent, on the run that spent it.
                        if matches!(reason, Some(Why::AlreadyRan { run: last, .. }) if Some(*last) == run)
                        {
                            let (kind, text) = match merge {
                                true => (NoticeKind::MergeStuck, say::merge_stuck(cause)),
                                false => (NoticeKind::RunFailed, say::run_failed(run, cause)),
                            };
                            told.add(event, kind, run, text);
                        }
                        if cause == EndCause::HarnessError {
                            losses.extend(loss(events, event, run, cause, why));
                        }
                    }
                    CauseClass::HarnessWide => losses.extend(loss(events, event, run, cause, why)),
                    _ => {}
                }
            }
            "card.reviewed" => {
                told.mention(event, run);
                match event.data["verdict"].as_str() {
                    Some("approve") => {
                        // The rule, not the reason: the reason of a card whose review run has not yet
                        // closed is still `Running`, and a notice skipped now would be lost. A card
                        // that is not among `cards` (archived since) is nobody's to validate.
                        let may = card.is_some_and(|c| {
                            c.status == Status::Review
                                && c.review_state == Some(ReviewState::Approved)
                                && lead_may_validate(
                                    c,
                                    authors.get(&c.id).map(String::as_str),
                                    settings,
                                )
                                .is_ok()
                        });
                        if may {
                            let text = say::awaiting_validation(&event.actor);
                            told.once(event, NoticeKind::AwaitingValidation, run, text);
                        }
                    }
                    Some("changes") => told.rework_cap(event, card, reason),
                    _ => {}
                }
            }
            "card.returned" => {
                let text = say::merge_returned(field(event, "cause"));
                told.add(event, NoticeKind::MergeReturned, run, text);
                told.rework_cap(event, card, reason);
            }
            "card.worktree_kept" => {
                let text = match event.data["archived"].as_bool() {
                    Some(true) => say::archived_worktree_kept(),
                    _ => say::worktree_kept(),
                };
                told.add(event, NoticeKind::WorktreeKept, run, text);
            }
            "card.cleanup_failed" => {
                told.add(event, NoticeKind::WorktreeKept, run, say::cleanup_failed());
            }
            "card.commented" => told.mention(event, run),
            "request.asked" => {
                let text = say::request_asked(
                    &event.actor,
                    event.data["id"].as_i64(),
                    event.data["text"].as_str().unwrap_or_default(),
                );
                told.add(event, NoticeKind::RequestAsked, run, text);
            }
            "request.answered" => {
                let text = say::request_answered(event.data["id"].as_i64());
                told.add(event, NoticeKind::RequestAnswered, run, text);
            }
            "card.created" => {
                if event.data["proposal"].as_bool() == Some(true) {
                    let text = say::proposal(&event.actor);
                    told.add(event, NoticeKind::Proposal, run, text);
                }
                told.entered(event, field(event, "status"), reason);
            }
            "card.moved" | "card.reopened" => told.entered(event, field(event, "to"), reason),
            "card.validated" => told.entered(event, Some(Status::Done), reason),
            "run.unsandboxed" => {
                let text = say::run_unsandboxed(run, event.data["role"].as_str());
                told.add(event, NoticeKind::RunUnsandboxed, run, text);
            }
            "skills.synced" => {
                if let Some(skills) = kept(event) {
                    told.add(event, NoticeKind::SkillKept, run, say::skill_kept(&skills));
                }
            }
            _ => {}
        }
    }
    told.suspensions(losses);
    told.notices.sort_by_key(|n| n.event);
    told.notices
}

/// One line for each answer not applied yet (plan §9.3): they ride on a digest and are not notices —
/// acknowledging the inbox does not silence them, applying does.
pub fn reminders(unapplied: &[Request]) -> Vec<String> {
    unapplied.iter().map(|r| say::unapplied(r.id, r.card_id)).collect()
}

/// The text a hook or `wzdr wait` hands over; empty for no notice.
pub fn digest(notices: &[Notice]) -> String {
    if notices.is_empty() {
        return String::new();
    }
    let mut lines: Vec<String> =
        notices.iter().map(|n| say::digest_line(n.card, &n.text)).collect();
    lines.push(say::KEEP_WAITING.into());
    lines.join("\n")
}

struct Told {
    notices: Vec<Notice>,
}

impl Told {
    fn add(&mut self, event: &Event, kind: NoticeKind, run: Option<RunId>, text: String) {
        let card = event.card_id;
        self.notices.push(Notice { kind, card, run, text, event: event.id });
    }

    /// For what the state of the card says, not the event: once per card.
    fn once(&mut self, event: &Event, kind: NoticeKind, run: Option<RunId>, text: String) {
        if !self.notices.iter().any(|n| n.kind == kind && n.card == event.card_id) {
            self.add(event, kind, run, text);
        }
    }

    /// A comment that names the lead (the author is never named by their own comment).
    fn mention(&mut self, event: &Event, run: Option<RunId>) {
        let names = event.data["mentions"].as_array();
        if names.is_some_and(|names| names.iter().any(|name| name.as_str() == Some("lead"))) {
            self.add(event, NoticeKind::Mentioned, run, say::mentioned(&event.actor));
        }
    }

    fn rework_cap(&mut self, event: &Event, card: Option<&Card>, reason: Option<&Why>) {
        let capped = card.is_some_and(|c| c.rework_rounds > MAX_REWORK)
            || matches!(reason, Some(Why::ReworkCapReached { .. }));
        if capped {
            self.once(event, NoticeKind::ReworkCap, event.run_id, say::rework_cap());
        }
    }

    /// A card that enters a column and is held for a reason only the lead can see to.
    fn entered(&mut self, event: &Event, to: Option<Status>, reason: Option<&Why>) {
        let kind = match (to, reason) {
            (Some(Status::Review), Some(Why::NoReviewer | Why::NoIndependentReviewer { .. })) => {
                NoticeKind::NoReviewer
            }
            (
                Some(Status::Todo | Status::Review | Status::Done),
                Some(Why::SandboxUnavailable { .. }),
            ) => NoticeKind::SandboxUnavailable,
            _ => return,
        };
        if let Some(reason) = reason {
            self.once(event, kind, event.run_id, reason.sentence());
        }
    }

    /// One notice for each harness that lost runs in this batch.
    fn suspensions(&mut self, losses: Vec<Loss>) {
        let named = losses.iter().any(|l| l.harness.is_some());
        let mut seen: Vec<Option<String>> = Vec::new();
        for loss in losses {
            // A loss nobody can attribute is one of those that are named.
            if (named && loss.harness.is_none()) || seen.contains(&loss.harness) {
                continue;
            }
            let text =
                say::harness_suspended(loss.harness.as_deref(), loss.cause, loss.next_trial_at);
            self.add(loss.event, NoticeKind::HarnessSuspended, loss.run, text);
            seen.push(loss.harness);
        }
    }
}

/// `run.ended` does not name the harness: the card's reason does, else the run's start. One failure
/// of the harness suspends nothing: it takes the board to say so.
fn loss<'a>(
    events: &[Event],
    event: &'a Event,
    run: Option<RunId>,
    cause: EndCause,
    why: &BTreeMap<CardId, Why>,
) -> Option<Loss<'a>> {
    let started = events
        .iter()
        .find(|e| e.kind == "run.started" && number(e, "run").or(e.run_id) == run)
        .and_then(|e| e.data["harness"].as_str());
    let suspended = |reason: &Why| match reason {
        Why::HarnessSuspended { harness, cause, next_trial_at, .. } => {
            Some((harness.clone(), *cause, *next_trial_at))
        }
        _ => None,
    };
    let own = event.card_id.and_then(|id| why.get(&id)).and_then(suspended);
    let held = own.or_else(|| {
        why.values().filter_map(suspended).find(|(harness, held, _)| match started {
            Some(id) => id == harness,
            None => *held == cause,
        })
    });
    if cause == EndCause::HarnessError && held.is_none() {
        return None;
    }
    let harness = held.as_ref().map(|(id, _, _)| id.clone()).or_else(|| started.map(Into::into));
    let next_trial_at = held.map(|(_, _, at)| at);
    Some(Loss { event, run, cause, harness, next_trial_at })
}

fn field<T: DeserializeOwned>(event: &Event, name: &str) -> Option<T> {
    T::deserialize(&event.data[name]).ok()
}

fn number(event: &Event, name: &str) -> Option<i64> {
    event.data[name].as_i64()
}

/// The skills an upgrade left as the user had edited them, when it left any.
fn kept(event: &Event) -> Option<Vec<&str>> {
    let kept = &event.data["kept"];
    if let Some(list) = kept.as_array() {
        return (!list.is_empty()).then(|| list.iter().filter_map(|v| v.as_str()).collect());
    }
    kept.as_u64().filter(|n| *n > 0).map(|_| Vec::new())
}
