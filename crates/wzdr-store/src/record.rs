//! The journal (plan §6.3). `record` is the only writer of `events`.

use rusqlite::{Transaction, params};
use serde_json::Value;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, Card, CardId, Event, ProjectId, RunId, Timestamp};

use crate::db;

/// Every kind this crate writes; `docs/data-model.md` lists the same ones.
pub const EVENT_KINDS: &[&str] = &[
    "server.started",
    "server.recovered",
    "skills.synced",
    "project.created",
    "project.updated",
    "project.archived",
    "project.unarchived",
    "project.linked",
    "project.unlinked",
    "project.spec_revised",
    "project.repo_added",
    "project.repo_updated",
    "project.repo_removed",
    "role.saved",
    "setting.changed",
    "card.created",
    "card.updated",
    "card.moved",
    "card.validated",
    "card.reopened",
    "card.reviewed",
    "card.returned",
    "card.pull_request_opened",
    "card.pull_request_closed",
    "card.frozen",
    "card.unfrozen",
    "card.relaunched",
    "card.merged",
    "card.worktree_kept",
    "card.cleanup_failed",
    "card.archived",
    "card.commented",
    "proposal.accepted",
    "proposal.dismissed",
    "request.asked",
    "request.answered",
    "request.withdrawn",
    "request.applied",
    "run.started",
    "run.session",
    "run.unsandboxed",
    "run.message",
    "run.nudged",
    "run.ended",
    "harness.resumed",
    "harness.quota",
    "deliverable.delivered",
    "lead.session",
    "mention.read",
    "note.added",
    "note.promoted",
    "note.discarded",
];

/// One mutation's transaction, and the events it will publish once committed.
pub(crate) struct Tx<'c> {
    pub db: Transaction<'c>,
    pub events: Vec<Event>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn record(
    tx: &mut Tx<'_>,
    actor: &Actor,
    run: Option<RunId>,
    kind: &str,
    project: Option<ProjectId>,
    card: Option<CardId>,
    data: Value,
    now: Timestamp,
) -> Result<(), Error> {
    if !EVENT_KINDS.contains(&kind) {
        return Err(Error::Internal(format!("`{kind}` is not a kind of the journal")));
    }
    let actor = actor.label();
    tx.db
        .execute(
            "INSERT INTO events (at, actor, run_id, kind, project_id, card_id, data)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![now, actor, run, kind, project, card, data.to_string()],
        )
        .map_err(db)?;
    tx.events.push(Event {
        id: tx.db.last_insert_rowid(),
        at: now,
        actor,
        run_id: run,
        kind: kind.to_owned(),
        project_id: project,
        card_id: card,
        data,
    });
    Ok(())
}

/// The run an actor acts from, when it is an agent.
pub(crate) fn run_of(actor: &Actor) -> Option<RunId> {
    match actor {
        Actor::Agent { run, .. } => Some(*run),
        _ => None,
    }
}

/// An event on a card, from the actor's own run.
pub(crate) fn record_card(
    tx: &mut Tx<'_>,
    actor: &Actor,
    kind: &str,
    card: &Card,
    data: Value,
    now: Timestamp,
) -> Result<(), Error> {
    record(tx, actor, run_of(actor), kind, Some(card.project_id), Some(card.id), data, now)
}
