//! The runs: the claim, what a run says while it lives, its end, and what the merge queue does to a card.

use std::collections::BTreeSet;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};
use wzdr_core::changes::Landed;
use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, Card, CardId, EndCause, Role, Run, RunId, RunKind, SandboxMode, Status, Timestamp,
    Usage, VerifyFacts,
};
use wzdr_core::rules::{self, MAX_COMMENT};
use wzdr_core::snapshot::Launch;

use crate::record::{Tx, record, record_card};
use crate::{
    Store, cards, column_json, column_required, column_word, comments, db, json, roles, tokens,
    word,
};

/// The kinds `note_run` and `note_system` take from their callers (plan §6.3).
const RUN_NOTES: [&str; 2] = ["run.message", "run.nudged"];
const SYSTEM_NOTES: [&str; 3] = ["server.started", "server.recovered", "skills.synced"];

#[derive(Debug, Clone)]
pub struct Claimed {
    pub run: Run,
    /// The run's token, in clear this once; empty for a merge, which has no agent to hold one.
    pub token: String,
    pub card: Card,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunEnding {
    pub cause: EndCause,
    pub note: Option<String>,
    /// The project's check that failed, when one did; `None` for every other end.
    pub verify: Option<VerifyFacts>,
    pub reset_at: Option<Timestamp>,
    pub head_sha: Option<String>,
    pub usage: Usage,
}

pub(crate) const COLUMNS: &str = "id, card_id, kind, role, instance, harness, entry_seq, session,
    resumed_from, sandboxed, trial, started_at, ended_at, outcome, cause, note, verify, reset_at,
    head_sha, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd";

/// The statement of `Store::runs_between`: `?1` and `?2` are the window, `?3` the limit. Public for the
/// test that asks SQLite which index serves it.
#[doc(hidden)]
pub fn runs_between_sql() -> String {
    format!(
        "SELECT {COLUMNS} FROM runs
         WHERE started_at <= ?2 AND (ended_at IS NULL OR ended_at >= ?1)
         ORDER BY started_at DESC, id DESC LIMIT ?3"
    )
}

pub(crate) fn from_row(row: &Row<'_>) -> rusqlite::Result<Run> {
    // SQLite holds signed integers; a count of tokens is never negative.
    let tokens = |name: &str| row.get::<_, i64>(name).map(|n| u64::try_from(n).unwrap_or(0));
    Ok(Run {
        id: row.get("id")?,
        card_id: row.get("card_id")?,
        kind: column_required(row, "kind")?,
        role: row.get("role")?,
        instance: row.get("instance")?,
        harness: row.get("harness")?,
        entry_seq: row.get("entry_seq")?,
        session: row.get("session")?,
        resumed_from: row.get("resumed_from")?,
        sandboxed: row.get("sandboxed")?,
        trial: row.get("trial")?,
        started_at: row.get("started_at")?,
        ended_at: row.get("ended_at")?,
        outcome: column_word(row, "outcome")?,
        cause: column_word(row, "cause")?,
        note: row.get("note")?,
        verify: column_json(row, "verify")?,
        reset_at: row.get("reset_at")?,
        head_sha: row.get("head_sha")?,
        usage: Usage {
            input_tokens: tokens("input_tokens")?,
            output_tokens: tokens("output_tokens")?,
            cache_read_tokens: tokens("cache_read_tokens")?,
            cache_write_tokens: tokens("cache_write_tokens")?,
            cost_usd: row.get("cost_usd")?,
        },
    })
}

fn load(conn: &Connection, id: RunId) -> Result<Run, Error> {
    conn.query_row(&format!("SELECT {COLUMNS} FROM runs WHERE id = ?1"), [id], from_row)
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("there is no run {id}")))
}

/// The card of a merge run: what the queue does to a card, it does from that card's own run.
fn merging(conn: &Connection, run: RunId, card: CardId) -> Result<Card, Error> {
    let found = load(conn, run)?;
    if found.kind != RunKind::Merge || found.card_id != card {
        return Err(Error::Conflict(format!("run {run} is not a merge of card {card}")));
    }
    cards::load(conn, card)
}

/// Whether the card's journal holds an event of `kind` written after `run` started.
fn journaled_since_start(
    conn: &Connection,
    card: CardId,
    run: RunId,
    kind: &str,
) -> Result<bool, Error> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM events WHERE card_id = ?1 AND kind = ?3 AND id >
           (SELECT id FROM events WHERE card_id = ?1 AND run_id = ?2 AND kind = 'run.started'))",
        params![card, run, kind],
        |row| row.get(0),
    )
    .map_err(db)
}

/// The card goes back to its author: its merge failed on the branch's account.
fn send_back(
    tx: &mut Tx<'_>,
    card: &mut Card,
    run: RunId,
    cause: EndCause,
    note: &str,
    now: Timestamp,
) -> Result<(), Error> {
    cards::place(&tx.db, card, Status::InProgress)?;
    cards::clear_validation(card);
    cards::clear_review(card);
    card.returned_cause = Some(cause);
    card.pull_request = None;
    card.rework_rounds += 1;
    cards::new_entry(card, now);
    cards::save(&tx.db, card, now)?;
    // The author reads the comment: the cause's phrase, then the note's facts in a code block. The
    // note alone says what happened - a page says the cause's sentence in its own language, and the
    // run's own line is not said twice.
    let body = match note.trim() {
        "" => format!("The merge failed: {}.", cause.phrase()),
        facts => format!(
            "The merge failed: {}.\n\n{}",
            cause.phrase(),
            code_block(&facts.chars().take(MAX_COMMENT).collect::<String>())
        ),
    };
    comments::insert(&tx.db, card.id, &Actor::System.label(), Some(run), &body, now)?;
    let data = json!({"cause": cause, "run": run});
    let (project, id) = (Some(card.project_id), Some(card.id));
    record(tx, &Actor::System, Some(run), "card.returned", project, id, data, now)
}

/// A text no reader takes for Markdown: fenced with more backticks than any run of them inside.
fn code_block(text: &str) -> String {
    let inside = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((inside + 1).max(3));
    format!("{fence}\n{text}\n{fence}")
}

/// What an agent run is made of; a merge has none of it.
struct Agent {
    role: String,
    instance: u32,
    harness: String,
}

fn agent_of(launch: &Launch, role: Option<&Role>) -> Result<Option<Agent>, Error> {
    let Some(role) = role else { return Ok(None) };
    let (Some(instance), Some(harness)) = (launch.instance, launch.harness.clone()) else {
        return Err(Error::Invalid("a run of a role names its instance and its harness".into()));
    };
    if instance < 1 || instance > role.max_instances {
        return Err(Error::Conflict(format!(
            "the role `{}` has instances 1 to {}, not {instance}",
            role.name, role.max_instances
        )));
    }
    Ok(Some(Agent { role: role.name.clone(), instance, harness }))
}

impl Store {
    /// Takes a launch the dispatcher proposed, if the rules still allow it (plan §8.5).
    pub fn claim_run(&self, launch: &Launch, now: Timestamp) -> Result<Claimed, Error> {
        self.mutate(|tx| {
            let mut card = cards::load(&tx.db, launch.card)?;
            let role = match &launch.role {
                Some(name) => Some(
                    roles::all(&tx.db)?
                        .into_iter()
                        .find(|r| r.name == *name)
                        .ok_or_else(|| Error::Conflict(format!("there is no role `{name}`")))?,
                ),
                None => None,
            };
            rules::check_claim(&card, launch.kind, role.as_ref())?;
            let agent = agent_of(launch, role.as_ref())?;
            let sandboxed = role.as_ref().is_none_or(|r| r.sandbox == SandboxMode::Enforced);
            tx.db
                .execute(
                    "INSERT INTO runs (card_id, kind, role, instance, harness, entry_seq, session,
                       resumed_from, sandboxed, trial, started_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        card.id,
                        word(&launch.kind)?,
                        agent.as_ref().map(|a| &a.role),
                        agent.as_ref().map(|a| a.instance),
                        agent.as_ref().map(|a| &a.harness),
                        launch.entry_seq,
                        launch.session,
                        launch.resumed_from,
                        sandboxed,
                        launch.trial,
                        now
                    ],
                )
                // The two unique indexes are the locks of the system.
                .map_err(|e| match db(e) {
                    Error::Conflict(_) => Error::Conflict(format!(
                        "card {} already has an active run, or this instance of the role is busy",
                        card.id
                    )),
                    other => other,
                })?;
            let run = load(&tx.db, tx.db.last_insert_rowid())?;
            let project = Some(card.project_id);
            let mut token = String::new();
            if let Some(agent) = &agent {
                token = tokens::issue(&tx.db, "run", Some(run.id), now)?;
                if launch.kind == RunKind::Work && card.status == Status::Todo {
                    cards::place(&tx.db, &mut card, Status::InProgress)?;
                    cards::save(&tx.db, &mut card, now)?;
                    let actor = Actor::Agent {
                        role: agent.role.clone(),
                        instance: agent.instance,
                        run: run.id,
                        card: card.id,
                        kind: run.kind,
                        harness: agent.harness.clone(),
                    };
                    let data = json!({"from": Status::Todo, "to": card.status, "by_claim": true});
                    record_card(tx, &actor, "card.moved", &card, data, now)?;
                }
            }
            let data = json!({
                "run": run.id,
                "kind": run.kind,
                "role": run.role,
                "instance": run.instance,
                "harness": run.harness,
                "entry_seq": run.entry_seq,
                "resumed_from": run.resumed_from,
                "sandboxed": run.sandboxed,
                "trial": run.trial,
            });
            let system = Actor::System;
            record(tx, &system, Some(run.id), "run.started", project, Some(card.id), data, now)?;
            if !sandboxed {
                let data = json!({"run": run.id, "role": run.role});
                let kind = "run.unsandboxed";
                record(tx, &system, Some(run.id), kind, project, Some(card.id), data, now)?;
            }
            Ok(Claimed { run, token, card })
        })
    }

    pub fn set_run_session(&self, run: RunId, session: &str, now: Timestamp) -> Result<(), Error> {
        self.mutate(|tx| {
            let card = cards::load(&tx.db, load(&tx.db, run)?.card_id)?;
            tx.db
                .execute("UPDATE runs SET session = ?2 WHERE id = ?1", params![run, session])
                .map_err(db)?;
            let data = json!({"run": run, "session": session});
            let (project, card) = (Some(card.project_id), Some(card.id));
            record(tx, &Actor::System, Some(run), "run.session", project, card, data, now)
        })
    }

    /// `run.message` or `run.nudged`; `data` is an object, to which the run's id is added.
    pub fn note_run(
        &self,
        run: RunId,
        kind: &str,
        data: Value,
        now: Timestamp,
    ) -> Result<(), Error> {
        self.mutate(|tx| {
            if !RUN_NOTES.contains(&kind) {
                return Err(Error::Internal(format!("`{kind}` is not a note on a run")));
            }
            let Value::Object(mut data) = data else {
                return Err(Error::Internal("the data of a note is an object".into()));
            };
            let card = cards::load(&tx.db, load(&tx.db, run)?.card_id)?;
            data.insert("run".into(), json!(run));
            let (project, card) = (Some(card.project_id), Some(card.id));
            record(tx, &Actor::System, Some(run), kind, project, card, Value::Object(data), now)
        })
    }

    /// `server.started`, `server.recovered` or `skills.synced`.
    pub fn note_system(&self, kind: &str, data: Value, now: Timestamp) -> Result<(), Error> {
        self.mutate(|tx| {
            if !SYSTEM_NOTES.contains(&kind) {
                return Err(Error::Internal(format!("`{kind}` is not a note of the server")));
            }
            record(tx, &Actor::System, None, kind, None, None, data, now)
        })
    }

    /// The end moves the run alone, never the card (GC8). A run already ended is returned as it is.
    pub fn end_run(&self, run: RunId, ending: &RunEnding, now: Timestamp) -> Result<Run, Error> {
        self.mutate(|tx| {
            let before = load(&tx.db, run)?;
            if before.ended_at.is_some() {
                return Ok(before);
            }
            let card = cards::load(&tx.db, before.card_id)?;
            let usage = &ending.usage;
            let count = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
            let outcome = ending.cause.outcome();
            tx.db
                .execute(
                    "UPDATE runs SET ended_at = ?2, outcome = ?3, cause = ?4, note = ?5,
                       verify = ?6, reset_at = ?7, head_sha = ?8, input_tokens = ?9,
                       output_tokens = ?10, cache_read_tokens = ?11, cache_write_tokens = ?12,
                       cost_usd = ?13
                     WHERE id = ?1",
                    params![
                        run,
                        now,
                        word(&outcome)?,
                        word(&ending.cause)?,
                        ending.note,
                        ending.verify.as_ref().map(json).transpose()?,
                        ending.reset_at,
                        ending.head_sha,
                        count(usage.input_tokens),
                        count(usage.output_tokens),
                        count(usage.cache_read_tokens),
                        count(usage.cache_write_tokens),
                        usage.cost_usd,
                    ],
                )
                .map_err(db)?;
            tokens::revoke_run(&tx.db, run, now)?;
            let data = json!({
                "run": run,
                "kind": before.kind,
                "outcome": outcome,
                "cause": ending.cause,
                "note": ending.note,
                "verify": ending.verify,
                "reset_at": ending.reset_at,
            });
            let (project, card) = (Some(card.project_id), Some(card.id));
            record(tx, &Actor::System, Some(run), "run.ended", project, card, data, now)?;
            load(&tx.db, run)
        })
    }

    /// `sha` is empty when there was nothing to merge. Told again by the same run, it changes nothing:
    /// the queue replays its last step after a stop. A card reopened while the run was merging is
    /// journaled and not marked: what it holds now is still to be merged.
    pub fn mark_merged(
        &self,
        run: RunId,
        card: CardId,
        sha: &str,
        files: &[String],
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mark_landed(run, card, &Landed { base: None, sha: sha.to_owned() }, files, now)
    }

    /// [`Store::mark_merged`], with where the main branch was before: what the card changed stays
    /// readable once its branch is gone.
    pub fn mark_landed(
        &self,
        run: RunId,
        card: CardId,
        landed: &Landed,
        files: &[String],
        now: Timestamp,
    ) -> Result<Card, Error> {
        let sha = &landed.sha;
        self.mutate(|tx| {
            let mut card = merging(&tx.db, run, card)?;
            if journaled_since_start(&tx.db, card.id, run, "card.merged")? {
                return Ok(card);
            }
            if !journaled_since_start(&tx.db, card.id, run, "card.reopened")? {
                card.merged_sha = Some(sha.clone());
                card.merged_at = Some(now);
                cards::save(&tx.db, &mut card, now)?;
            }
            let mut data = json!({"sha": sha, "files": files});
            if let Some(base) = &landed.base {
                data["base"] = json!(base);
            }
            let (project, id) = (Some(card.project_id), Some(card.id));
            record(tx, &Actor::System, Some(run), "card.merged", project, id, data, now)?;
            cards::thaw_met(tx, now)?;
            cards::load(&tx.db, card.id)
        })
    }

    /// What the last merge of the card recorded, whether the card was reopened since or not.
    pub fn landed(&self, card: CardId) -> Result<Option<Landed>, Error> {
        self.read(|conn| {
            conn.query_row(
                "SELECT data ->> 'sha', data ->> 'base' FROM events
                 WHERE card_id = ?1 AND kind = 'card.merged' ORDER BY id DESC LIMIT 1",
                [card],
                |row| {
                    let sha: Option<String> = row.get(0)?;
                    Ok(Landed { sha: sha.unwrap_or_default(), base: row.get(1)? })
                },
            )
            .optional()
            .map_err(db)
        })
    }

    /// A merged card whose worktree holds something the merge did not take keeps it (plan §9.5):
    /// said on the card and journaled for the lead, once for a merge.
    pub fn keep_worktree(&self, run: RunId, card: CardId, now: Timestamp) -> Result<(), Error> {
        self.mutate(|tx| {
            let card = cards::load(&tx.db, card)?;
            let said: bool = tx
                .db
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM events WHERE card_id = ?1
                       AND kind = 'card.worktree_kept' AND id > COALESCE((SELECT MAX(id) FROM events
                       WHERE card_id = ?1 AND kind = 'card.merged'), 0))",
                    [card.id],
                    |row| row.get(0),
                )
                .map_err(db)?;
            if said {
                return Ok(());
            }
            let id = card.id;
            let body = format!(
                "The card is merged. Its worktree `.worktrees/card-{id}` and its branch are kept: \
                 they hold work the merge did not take, or git could not say that they hold none. \
                 Take out of them what you want to keep. Once nothing there is uncommitted and \
                 `card/{id}` has no commit of its own, the next merge or start removes them."
            );
            comments::insert(&tx.db, id, &Actor::System.label(), Some(run), &body, now)?;
            let kind = "card.worktree_kept";
            let (project, data) = (Some(card.project_id), json!({"run": run}));
            record(tx, &Actor::System, Some(run), kind, project, Some(id), data, now)
        })
    }

    /// An archived card's worktree stays (plan §14): it holds uncommitted work, or git could not say
    /// that it holds none. Said on the card by the system, which no rule on a comment of an archived
    /// card stops (that rule judges actors), and journaled for the lead, once for each archiving.
    pub fn keep_archived_worktree(&self, card: CardId, now: Timestamp) -> Result<(), Error> {
        self.mutate(|tx| {
            let card = cards::load(&tx.db, card)?;
            let said: bool = tx
                .db
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM events WHERE card_id = ?1
                       AND kind = 'card.worktree_kept' AND id > COALESCE((SELECT MAX(id) FROM events
                       WHERE card_id = ?1 AND kind = 'card.archived'), 0))",
                    [card.id],
                    |row| row.get(0),
                )
                .map_err(db)?;
            if said {
                return Ok(());
            }
            let id = card.id;
            let body = format!(
                "The card is archived. Its worktree `.worktrees/card-{id}` and its branch are \
                 kept: the worktree holds uncommitted work, or git could not say that it holds \
                 none. Take out of it what you want to keep. Once nothing there is uncommitted, \
                 the next merge or start removes the worktree; the branch `card/{id}` stays."
            );
            comments::insert(&tx.db, id, &Actor::System.label(), None, &body, now)?;
            let kind = "card.worktree_kept";
            let (project, data) = (Some(card.project_id), json!({"archived": true}));
            record(tx, &Actor::System, None, kind, project, Some(id), data, now)
        })
    }

    /// The clean-up of a merged or archived card failed, and what it had not removed stays: said on
    /// the card by the system and journaled for the lead, once for each merge or archiving. The
    /// sweeps that try again say nothing more.
    pub fn cleanup_failed(&self, card: CardId, error: &str, now: Timestamp) -> Result<(), Error> {
        self.mutate(|tx| {
            let card = cards::load(&tx.db, card)?;
            let said: bool = tx
                .db
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM events WHERE card_id = ?1
                       AND kind = 'card.cleanup_failed' AND id > COALESCE((SELECT MAX(id) FROM events
                       WHERE card_id = ?1 AND kind IN ('card.merged', 'card.archived')), 0))",
                    [card.id],
                    |row| row.get(0),
                )
                .map_err(db)?;
            if said {
                return Ok(());
            }
            let id = card.id;
            let body = format!(
                "The clean-up of this card failed. Its private object store is deleted only once \
                 what the repository needs of it is packed there: keep \
                 `.worktrees/card-{id}` and the store until then. The next merge or start tries \
                 again. The error:\n{error}"
            );
            // A long error of git must not be what the length limit refuses.
            let body: String = body.chars().take(2000).collect();
            comments::insert(&tx.db, id, &Actor::System.label(), None, &body, now)?;
            let kind = "card.cleanup_failed";
            let (project, data) = (Some(card.project_id), json!({"error": error}));
            record(tx, &Actor::System, None, kind, project, Some(id), data, now)
        })
    }

    /// The merge failed on the branch's account: the card goes back to its author (plan §9.4).
    pub fn return_card(
        &self,
        run: RunId,
        card: CardId,
        cause: EndCause,
        note: &str,
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = merging(&tx.db, run, card)?;
            if card.status != Status::Done || card.archived_at.is_some() {
                return Err(Error::Conflict(format!(
                    "card {} is no longer waiting for its merge: there is nothing to return",
                    card.id
                )));
            }
            send_back(tx, &mut card, run, cause, note, now)?;
            Ok(card)
        })
    }

    /// The merge run opened the card's pull request: the card keeps its address and waits. A card
    /// reopened while the run was merging is not given it, and is told where it is.
    pub fn set_pull_request(
        &self,
        run: RunId,
        card: CardId,
        url: &str,
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = merging(&tx.db, run, card)?;
            let waits = card.status == Status::Done
                && card.merged_sha.is_none()
                && card.archived_at.is_none()
                && !journaled_since_start(&tx.db, card.id, run, "card.reopened")?;
            if waits {
                card.pull_request = Some(url.to_owned());
                cards::save(&tx.db, &mut card, now)?;
            } else {
                let body = format!(
                    "The card left its validation while its pull request was being opened. The \
                     pull request is open on the forge, and can still be merged there: {url}"
                );
                comments::insert(&tx.db, card.id, &Actor::System.label(), Some(run), &body, now)?;
            }
            let data = json!({"url": url});
            let (project, id) = (Some(card.project_id), Some(card.id));
            let kind = "card.pull_request_opened";
            record(tx, &Actor::System, Some(run), kind, project, id, data, now)?;
            Ok(card)
        })
    }

    /// The cards that are done, not merged, and wait for the forge.
    pub fn cards_awaiting_pull_request(&self) -> Result<Vec<Card>, Error> {
        self.read(|conn| {
            let columns = cards::COLUMNS;
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {columns} FROM cards WHERE status = 'done' AND merged_sha IS NULL
                     AND pull_request IS NOT NULL AND archived_at IS NULL ORDER BY id"
                ))
                .map_err(db)?;
            let rows = statement.query_map([], cards::from_row).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    /// The pull request was closed without a merge: the card goes back to its author as a failed
    /// merge does, and loses the address.
    pub fn close_pull_request(&self, card: CardId, now: Timestamp) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = cards::load(&tx.db, card)?;
            let waits = card.status == Status::Done
                && card.merged_sha.is_none()
                && card.archived_at.is_none();
            let Some(url) = card.pull_request.clone().filter(|_| waits) else {
                return Err(Error::Conflict(format!(
                    "card {} is not waiting for a pull request",
                    card.id
                )));
            };
            let run: RunId = tx
                .db
                .query_row(
                    "SELECT id FROM runs WHERE card_id = ?1 AND kind = 'merge'
                     ORDER BY id DESC LIMIT 1",
                    [card.id],
                    |row| row.get(0),
                )
                .map_err(db)?;
            let cause = EndCause::PullRequestClosed;
            let (project, id) = (Some(card.project_id), Some(card.id));
            let kind = "card.pull_request_closed";
            record(tx, &Actor::System, Some(run), kind, project, id, json!({"url": url}), now)?;
            send_back(tx, &mut card, run, cause, &url, now)?;
            Ok(card)
        })
    }

    pub fn run(&self, id: RunId) -> Result<Run, Error> {
        self.read(|conn| load(conn, id))
    }

    /// Newest first; of one card or of all.
    pub fn runs(&self, card: Option<CardId>, active_only: bool) -> Result<Vec<Run>, Error> {
        self.read(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM runs
                     WHERE (?1 IS NULL OR card_id = ?1) AND (NOT ?2 OR ended_at IS NULL)
                     ORDER BY id DESC"
                ))
                .map_err(db)?;
            let rows = statement.query_map(params![card, active_only], from_row).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    /// The harnesses a run was ever started on: each of them worked here at least once.
    pub fn harnesses_ever_run(&self) -> Result<BTreeSet<String>, Error> {
        self.read(|conn| {
            let mut statement = conn
                .prepare("SELECT DISTINCT harness FROM runs WHERE harness IS NOT NULL")
                .map_err(db)?;
            let rows = statement.query_map([], |row| row.get(0)).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    /// The runs that overlap `[from, to]` — started before its end, not ended before its start —,
    /// oldest first; the newest `limit` when there are more.
    pub fn runs_between(
        &self,
        from: Timestamp,
        to: Timestamp,
        limit: usize,
    ) -> Result<Vec<Run>, Error> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.read(|conn| {
            let mut statement = conn.prepare(&runs_between_sql()).map_err(db)?;
            let rows = statement.query_map(params![from, to, limit], from_row).map_err(db)?;
            let mut runs: Vec<Run> = rows.collect::<Result<_, _>>().map_err(db)?;
            runs.reverse();
            Ok(runs)
        })
    }
}
