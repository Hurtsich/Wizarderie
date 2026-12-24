//! The cards: each gesture on one is a rule of `wzdr_core::rules`, the write and its event.

use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde_json::{Map, Value, json};
use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, Card, CardId, CardPatch, Freeze, NewCard, NewFreeze, NewGesture, Priority, ProjectId,
    Proposal, ReviewState, RunKind, Status, Timestamp, Verdict,
};
use wzdr_core::rules::{self, MAX_REASON, MoveFacts};

use crate::record::{Tx, record, record_card, run_of};
use crate::{
    Store, column_json, column_required, column_word, comments, db, json as to_json, mentions,
    projects, repos, roles, settings, word,
};

/// A new card goes this far under the last one of its column (plan §5).
const POSITION_STEP: f64 = 1024.0;

/// `None` takes every project, every column. `archived`: the archived cards instead of the live ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardFilter {
    pub project: Option<String>,
    pub status: Option<Status>,
    pub archived: bool,
    /// The cards whose assignee or reviewer is this name.
    pub holder: Option<String>,
}

pub(crate) const COLUMNS: &str = "id, project_id, parent_id, title, description, status, position,
    priority, assignee, reviewer, review_state, reviewed_by, reviewed_harness, approved_sha,
    validated_by, validated_at, validated_sha, delegated, returned_cause, frozen_at, frozen_by,
    frozen_reason, frozen_until_cards, frozen_until_request, proposal, gesture_for, entry_seq, entered_at,
    rework_rounds, merged_sha, merged_at, created_by, created_at, updated_at, archived_at,
    (SELECT name FROM project_repos WHERE project_repos.id = cards.repo_id) AS repo, pull_request";

pub(crate) fn from_row(row: &Row<'_>) -> rusqlite::Result<Card> {
    let frozen = match row.get::<_, Option<Timestamp>>("frozen_at")? {
        Some(since) => Some(Freeze {
            since,
            by: row.get("frozen_by")?,
            reason: row.get("frozen_reason")?,
            until_cards: column_json(row, "frozen_until_cards")?.unwrap_or_default(),
            until_request: row.get("frozen_until_request")?,
        }),
        None => None,
    };
    Ok(Card {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        parent_id: row.get("parent_id")?,
        title: row.get("title")?,
        description: row.get("description")?,
        status: column_required(row, "status")?,
        position: row.get("position")?,
        priority: column_required(row, "priority")?,
        assignee: row.get("assignee")?,
        reviewer: row.get("reviewer")?,
        review_state: column_word(row, "review_state")?,
        reviewed_by: row.get("reviewed_by")?,
        reviewed_harness: row.get("reviewed_harness")?,
        approved_sha: row.get("approved_sha")?,
        validated_by: row.get("validated_by")?,
        validated_at: row.get("validated_at")?,
        validated_sha: row.get("validated_sha")?,
        delegated: row.get("delegated")?,
        returned_cause: column_word(row, "returned_cause")?,
        frozen,
        proposal: column_word(row, "proposal")?,
        gesture_for: row.get("gesture_for")?,
        entry_seq: row.get("entry_seq")?,
        entered_at: row.get("entered_at")?,
        rework_rounds: row.get("rework_rounds")?,
        merged_sha: row.get("merged_sha")?,
        merged_at: row.get("merged_at")?,
        created_by: row.get("created_by")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        archived_at: row.get("archived_at")?,
        repo: row.get("repo")?,
        pull_request: row.get("pull_request")?,
    })
}

pub(crate) fn find(conn: &Connection, id: CardId) -> Result<Option<Card>, Error> {
    conn.query_row(&format!("SELECT {COLUMNS} FROM cards WHERE id = ?1"), [id], from_row)
        .optional()
        .map_err(db)
}

pub(crate) fn load(conn: &Connection, id: CardId) -> Result<Card, Error> {
    find(conn, id)?.ok_or_else(|| Error::NotFound(format!("there is no card {id}")))
}

/// Writes every column that can change.
pub(crate) fn save(conn: &Connection, card: &mut Card, now: Timestamp) -> Result<(), Error> {
    card.updated_at = now;
    let frozen = card.frozen.as_ref();
    let until_cards = frozen
        .filter(|f| !f.until_cards.is_empty())
        .map(|f| to_json(&f.until_cards))
        .transpose()?;
    conn.execute(
        "UPDATE cards SET parent_id = ?2, title = ?3, description = ?4, status = ?5, position = ?6,
           priority = ?7, assignee = ?8, reviewer = ?9, review_state = ?10, reviewed_by = ?11,
           reviewed_harness = ?12, approved_sha = ?13, validated_by = ?14, validated_at = ?15,
           validated_sha = ?16, delegated = ?17, returned_cause = ?18, frozen_at = ?19,
           frozen_by = ?20, frozen_reason = ?21, frozen_until_cards = ?22,
           frozen_until_request = ?23, proposal = ?24, entry_seq = ?25, entered_at = ?26,
           rework_rounds = ?27, merged_sha = ?28, merged_at = ?29, updated_at = ?30,
           archived_at = ?31, pull_request = ?32
         WHERE id = ?1",
        params![
            card.id,
            card.parent_id,
            card.title,
            card.description,
            word(&card.status)?,
            card.position,
            word(&card.priority)?,
            card.assignee,
            card.reviewer,
            card.review_state.as_ref().map(word).transpose()?,
            card.reviewed_by,
            card.reviewed_harness,
            card.approved_sha,
            card.validated_by,
            card.validated_at,
            card.validated_sha,
            card.delegated,
            card.returned_cause.as_ref().map(word).transpose()?,
            frozen.map(|f| f.since),
            frozen.map(|f| &f.by),
            frozen.map(|f| &f.reason),
            until_cards,
            frozen.and_then(|f| f.until_request),
            card.proposal.as_ref().map(word).transpose()?,
            card.entry_seq,
            card.entered_at,
            card.rework_rounds,
            card.merged_sha,
            card.merged_at,
            card.updated_at,
            card.archived_at,
            card.pull_request,
        ],
    )
    .map_err(db)?;
    Ok(())
}

/// The place at the bottom of a column.
pub(crate) fn bottom(conn: &Connection, project: ProjectId, status: Status) -> Result<f64, Error> {
    let last: Option<f64> = conn
        .query_row(
            "SELECT max(position) FROM cards
             WHERE project_id = ?1 AND status = ?2 AND archived_at IS NULL",
            params![project, word(&status)?],
            |row| row.get(0),
        )
        .map_err(db)?;
    Ok(last.unwrap_or(0.0) + POSITION_STEP)
}

/// The card asks for a run again (plan §8.2).
pub(crate) fn new_entry(card: &mut Card, now: Timestamp) {
    card.entry_seq += 1;
    card.entered_at = now;
}

/// Moves a card to another column, at its bottom.
pub(crate) fn place(conn: &Connection, card: &mut Card, status: Status) -> Result<(), Error> {
    if card.status != status {
        card.position = bottom(conn, card.project_id, status)?;
        card.status = status;
    }
    Ok(())
}

pub(crate) fn clear_review(card: &mut Card) {
    card.review_state = None;
    card.reviewed_by = None;
    card.reviewed_harness = None;
    card.approved_sha = None;
}

pub(crate) fn clear_validation(card: &mut Card) {
    card.validated_by = None;
    card.validated_at = None;
    card.validated_sha = None;
    card.delegated = false;
}

/// The harness of the card's last work run.
pub(crate) fn author_harness(conn: &Connection, id: CardId) -> Result<Option<String>, Error> {
    conn.query_row(
        "SELECT harness FROM runs WHERE card_id = ?1 AND kind = 'work' ORDER BY id DESC LIMIT 1",
        [id],
        |row| row.get(0),
    )
    .optional()
    .map(Option::flatten)
    .map_err(db)
}

/// The kind of the run active on the card; there is one at most.
pub(crate) fn active_run(conn: &Connection, id: CardId) -> Result<Option<RunKind>, Error> {
    conn.query_row("SELECT kind FROM runs WHERE card_id = ?1 AND ended_at IS NULL", [id], |row| {
        column_required(row, "kind")
    })
    .optional()
    .map_err(db)
}

/// Sub-cards that are neither `done` nor archived.
fn open_sub_cards(conn: &Connection, id: CardId) -> Result<Vec<CardId>, Error> {
    let mut statement = conn
        .prepare(
            "SELECT id FROM cards WHERE parent_id = ?1 AND status <> 'done' AND archived_at IS NULL
             ORDER BY id",
        )
        .map_err(db)?;
    let rows = statement.query_map([id], |row| row.get(0)).map_err(db)?;
    rows.collect::<Result<_, _>>().map_err(db)
}

/// `parent` or one of its ancestors is `card`.
fn descends_from(conn: &Connection, parent: &Card, card: CardId) -> Result<bool, Error> {
    let mut next = Some(parent.id);
    while let Some(id) = next {
        if id == card {
            return Ok(true);
        }
        next = load(conn, id)?.parent_id;
    }
    Ok(false)
}

/// A request is closed once answered or withdrawn.
fn request_closed(conn: &Connection, id: i64) -> Result<Option<bool>, Error> {
    conn.query_row(
        "SELECT answered_at IS NOT NULL OR withdrawn_at IS NOT NULL FROM requests WHERE id = ?1",
        [id],
        |row| row.get(0),
    )
    .optional()
    .map_err(db)
}

/// Whether everything a freeze waits for has happened. A freeze with no trigger waits for a hand.
fn triggers_met(
    conn: &Connection,
    until_cards: &[CardId],
    until_request: Option<i64>,
) -> Result<bool, Error> {
    if until_cards.is_empty() && until_request.is_none() {
        return Ok(false);
    }
    for id in until_cards {
        // A gesture has nothing to merge: the user's validation meets it.
        let met = find(conn, *id)?.is_some_and(|c| {
            c.status == Status::Done && (c.merged_sha.is_some() || c.gesture_for.is_some())
        });
        if !met {
            return Ok(false);
        }
    }
    match until_request {
        Some(id) => Ok(request_closed(conn, id)? == Some(true)),
        None => Ok(true),
    }
}

/// How a freeze meets the one the card already has.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Meets {
    /// A hand's freeze: it replaces the reason and the triggers.
    Replace,
    /// A request or a gesture asked with `freeze`: its trigger joins the ones the card waits for.
    Join,
}

/// Freezes `card` inside a mutation: the gesture itself, or a request asked with `freeze`.
pub(crate) fn freeze(
    tx: &mut crate::record::Tx<'_>,
    actor: &Actor,
    card: &mut Card,
    new: &NewFreeze,
    meets: Meets,
    now: Timestamp,
) -> Result<(), Error> {
    let met = triggers_met(&tx.db, &new.until_cards, new.until_request)?;
    rules::check_freeze(actor, card, new, met)?;
    for id in &new.until_cards {
        if *id == card.id {
            return Err(Error::Invalid(format!("card {id} cannot wait for itself")));
        }
        load(&tx.db, *id)?;
    }
    if let Some(id) = new.until_request
        && request_closed(&tx.db, id)?.is_none()
    {
        return Err(Error::NotFound(format!("there is no request {id}")));
    }
    let replaced = card.frozen.as_ref().map(|f| {
        json!({"reason": f.reason, "until_cards": f.until_cards, "until_request": f.until_request})
    });
    // A freeze that waits for a hand holds nothing to join: it is replaced, whoever freezes.
    let held = match (meets, card.frozen.clone()) {
        (Meets::Join, Some(f)) if !f.until_cards.is_empty() || f.until_request.is_some() => Some(f),
        _ => None,
    };
    let joined = held.is_some();
    let frozen = match held {
        Some(old) => {
            let mut until_cards = old.until_cards.clone();
            for id in &new.until_cards {
                if !until_cards.contains(id) {
                    until_cards.push(*id);
                }
            }
            Freeze {
                by: actor.label(),
                reason: format!("{}; {}", old.reason, new.reason)
                    .chars()
                    .take(MAX_REASON)
                    .collect(),
                since: old.since,
                until_cards,
                until_request: new.until_request.or(old.until_request),
            }
        }
        None => Freeze {
            by: actor.label(),
            reason: new.reason.clone(),
            since: now,
            until_cards: new.until_cards.clone(),
            until_request: new.until_request,
        },
    };
    let (until_cards, until_request) = (frozen.until_cards.clone(), frozen.until_request);
    let reason = frozen.reason.clone();
    card.frozen = Some(frozen);
    save(&tx.db, card, now)?;
    let data = json!({
        "reason": reason,
        "until_cards": until_cards,
        "until_request": until_request,
        "replaced": replaced,
        "joined": joined,
    });
    record_card(tx, actor, "card.frozen", card, data, now)
}

/// Thaws, as the system, every card whose triggers are now all met (plan §7.5).
pub(crate) fn thaw_met(tx: &mut crate::record::Tx<'_>, now: Timestamp) -> Result<(), Error> {
    let waiting: Vec<Card> = {
        let mut statement = tx
            .db
            .prepare(&format!(
                "SELECT {COLUMNS} FROM cards WHERE frozen_at IS NOT NULL AND archived_at IS NULL
                 ORDER BY id"
            ))
            .map_err(db)?;
        let rows = statement.query_map([], from_row).map_err(db)?;
        rows.collect::<Result<_, _>>().map_err(db)?
    };
    for mut card in waiting {
        let Some(frozen) = card.frozen.clone() else { continue };
        if !triggers_met(&tx.db, &frozen.until_cards, frozen.until_request)? {
            continue;
        }
        let answered = match frozen.until_request {
            Some(id) => tx
                .db
                .query_row(
                    "SELECT answered_at IS NOT NULL FROM requests WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .map_err(db)?,
            None => false,
        };
        card.frozen = None;
        // A gesture done is news too: the agent that asked for it goes on from there.
        let gestured = {
            let mut done = false;
            for id in &frozen.until_cards {
                done |= find(&tx.db, *id)?.is_some_and(|g| g.gesture_for == Some(card.id));
            }
            done
        };
        // The answer is news for whoever works on the card: it asks for a run again.
        if answered || gestured {
            new_entry(&mut card, now);
        }
        save(&tx.db, &mut card, now)?;
        let how = match (frozen.until_cards.is_empty(), frozen.until_request) {
            (false, None) => "cards",
            (true, _) => "request",
            (false, Some(_)) => "cards_and_request",
        };
        let data = json!({"auto": true, "how": how});
        record_card(tx, &Actor::System, "card.unfrozen", &card, data, now)?;
    }
    Ok(())
}

fn changed(changes: &mut Map<String, Value>, field: &str, from: Value, to: Value) {
    changes.insert(field.to_owned(), json!({"from": from, "to": to}));
}

/// The creation of a card, inside the transaction of whoever creates it: `create_card`, and the
/// promotion of a note.
pub(crate) fn create_in(
    tx: &mut Tx<'_>,
    actor: &Actor,
    new: &NewCard,
    now: Timestamp,
) -> Result<Card, Error> {
    create_on_in(tx, actor, new, None, now)
}

/// `create_in` on a repository more of the project: the one named, else the parent's, else none.
/// `Some("")` is the project's own.
pub(crate) fn create_on_in(
    tx: &mut Tx<'_>,
    actor: &Actor,
    new: &NewCard,
    repo: Option<&str>,
    now: Timestamp,
) -> Result<Card, Error> {
    let project = projects::load(&tx.db, &new.project)?;
    let parent = new.parent_id.map(|id| find(&tx.db, id)).transpose()?.flatten();
    rules::project_open(&project)?;
    rules::check_create(actor, new, parent.as_ref(), &roles::all(&tx.db)?)?;
    if let Some(parent) = &parent
        && parent.project_id != project.id
    {
        return Err(Error::Invalid(format!(
            "card {} is in another project: name a parent of project `{}`",
            parent.id, project.slug
        )));
    }
    let repo_id = match repo {
        Some("") => None,
        Some(name) => Some(repos::id_of(&tx.db, &project, name)?),
        None => match &parent {
            Some(parent) => parent
                .repo
                .as_deref()
                .map(|name| repos::id_of(&tx.db, &project, name))
                .transpose()?,
            None => None,
        },
    };
    let status = new.status.unwrap_or(Status::Backlog);
    let proposal = new.proposal.then_some(Proposal::Open);
    // Born in a column that asks for a run, the card has entered it once.
    let entries = i64::from(matches!(status, Status::Todo | Status::Review));
    let named = |name: &Option<String>| name.clone().filter(|n| !n.is_empty());
    tx.db
        .execute(
            "INSERT INTO cards (project_id, parent_id, title, description, status, position,
               priority, assignee, reviewer, proposal, entry_seq, entered_at, created_by,
               created_at, updated_at, repo_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?12, ?12, ?14)",
            params![
                project.id,
                new.parent_id,
                new.title,
                new.description,
                word(&status)?,
                bottom(&tx.db, project.id, status)?,
                word(&new.priority.unwrap_or(Priority::Medium))?,
                named(&new.assignee),
                named(&new.reviewer),
                proposal.as_ref().map(word).transpose()?,
                entries,
                now,
                actor.label(),
                repo_id,
            ],
        )
        .map_err(db)?;
    let card = load(&tx.db, tx.db.last_insert_rowid())?;
    let data = json!({"title": card.title, "status": status, "proposal": new.proposal});
    record_card(tx, actor, "card.created", &card, data, now)?;
    Ok(card)
}

impl Store {
    pub fn create_card(&self, actor: &Actor, new: &NewCard, now: Timestamp) -> Result<Card, Error> {
        self.mutate(|tx| create_in(tx, actor, new, now))
    }

    /// `create_card` on a repository more of the project: the one named, else the parent's, else the
    /// project's own (plan I3 §7.3).
    pub fn create_card_on(
        &self,
        actor: &Actor,
        new: &NewCard,
        repo: Option<&str>,
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mutate(|tx| create_on_in(tx, actor, new, repo, now))
    }

    /// A card only a human can do, assigned to the user, which the asking card may wait for (plan §8).
    pub fn ask_gesture(
        &self,
        actor: &Actor,
        card: CardId,
        new: &NewGesture,
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut asker = load(&tx.db, card)?;
            rules::check_gesture(actor, &asker, new)?;
            tx.db
                .execute(
                    "INSERT INTO cards (project_id, title, description, status, position, priority,
                       assignee, gesture_for, entry_seq, entered_at, created_by, created_at,
                       updated_at)
                     VALUES (?1, ?2, ?3, 'todo', ?4, ?5, 'user', ?6, 1, ?7, ?8, ?7, ?7)",
                    params![
                        asker.project_id,
                        new.title.trim(),
                        new.description,
                        bottom(&tx.db, asker.project_id, Status::Todo)?,
                        word(&asker.priority)?,
                        asker.id,
                        now,
                        actor.label(),
                    ],
                )
                .map_err(db)?;
            let gesture = load(&tx.db, tx.db.last_insert_rowid())?;
            let data = json!({"title": gesture.title, "status": gesture.status, "proposal": false,
                              "gesture_for": asker.id});
            record_card(tx, actor, "card.created", &gesture, data, now)?;
            if new.freeze {
                let waiting = NewFreeze {
                    reason: new.title.trim().chars().take(MAX_REASON).collect(),
                    until_cards: vec![gesture.id],
                    until_request: None,
                };
                freeze(tx, actor, &mut asker, &waiting, Meets::Join, now)?;
            }
            Ok(gesture)
        })
    }

    pub fn card(&self, id: CardId) -> Result<Card, Error> {
        self.read(|conn| load(conn, id))
    }

    /// By project, column and position.
    pub fn cards(&self, filter: &CardFilter) -> Result<Vec<Card>, Error> {
        self.read(|conn| {
            let mut sql = format!(
                "SELECT {COLUMNS} FROM cards WHERE archived_at IS {}",
                if filter.archived { "NOT NULL" } else { "NULL" }
            );
            let mut values = Vec::new();
            if let Some(slug) = &filter.project {
                values.push(projects::load(conn, slug)?.id.to_string());
                sql.push_str(&format!(" AND project_id = ?{}", values.len()));
            }
            if let Some(status) = filter.status {
                values.push(word(&status)?);
                sql.push_str(&format!(" AND status = ?{}", values.len()));
            }
            if let Some(name) = &filter.holder {
                values.push(name.clone());
                sql.push_str(&format!(
                    " AND (assignee = ?{n} OR reviewer = ?{n})",
                    n = values.len()
                ));
            }
            sql.push_str(
                " ORDER BY project_id,
                    CASE status WHEN 'backlog' THEN 0 WHEN 'todo' THEN 1 WHEN 'in_progress' THEN 2
                         WHEN 'review' THEN 3 ELSE 4 END,
                    position, id",
            );
            let mut statement = conn.prepare(&sql).map_err(db)?;
            let rows = statement.query_map(params_from_iter(values), from_row).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    pub fn update_card(
        &self,
        actor: &Actor,
        id: CardId,
        patch: &CardPatch,
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = load(&tx.db, id)?;
            let parent =
                patch.parent_id.filter(|p| *p != 0).map(|p| find(&tx.db, p)).transpose()?.flatten();
            rules::check_edit(actor, &card, patch, parent.as_ref(), &roles::all(&tx.db)?)?;
            if let Some(parent) = &parent
                && descends_from(&tx.db, parent, card.id)?
            {
                return Err(Error::Invalid(format!(
                    "card {} cannot be the parent of card {id}: that makes a cycle",
                    parent.id
                )));
            }
            let mut changes = Map::new();
            if let Some(title) = &patch.title
                && *title != card.title
            {
                changed(&mut changes, "title", json!(card.title), json!(title));
                card.title.clone_from(title);
            }
            if let Some(description) = &patch.description
                && *description != card.description
            {
                changes.insert("description".into(), json!({"changed": true}));
                card.description.clone_from(description);
            }
            if let Some(priority) = patch.priority
                && priority != card.priority
            {
                changed(&mut changes, "priority", json!(card.priority), json!(priority));
                card.priority = priority;
            }
            if let Some(assignee) = &patch.assignee {
                let assignee = Some(assignee.clone()).filter(|a| !a.is_empty());
                if assignee != card.assignee {
                    changed(&mut changes, "assignee", json!(card.assignee), json!(assignee));
                    card.assignee = assignee;
                }
            }
            if let Some(reviewer) = &patch.reviewer {
                let reviewer = Some(reviewer.clone()).filter(|r| !r.is_empty());
                if reviewer != card.reviewer {
                    changed(&mut changes, "reviewer", json!(card.reviewer), json!(reviewer));
                    card.reviewer = reviewer;
                    // A verdict belongs to its author (plan §7.3).
                    clear_review(&mut card);
                }
            }
            if let Some(parent) = patch.parent_id {
                let parent = Some(parent).filter(|p| *p != 0);
                if parent != card.parent_id {
                    changed(&mut changes, "parent_id", json!(card.parent_id), json!(parent));
                    card.parent_id = parent;
                }
            }
            if let Some(name) = &patch.repo {
                let name = Some(name.clone()).filter(|n| !n.is_empty());
                if name != card.repo {
                    let has_run: bool = tx
                        .db
                        .query_row(
                            "SELECT EXISTS (SELECT 1 FROM runs WHERE card_id = ?1)",
                            [card.id],
                            |row| row.get(0),
                        )
                        .map_err(db)?;
                    rules::check_card_repo(&card, has_run)?;
                    let project = projects::load_by_id(&tx.db, card.project_id)?;
                    let repo_id =
                        name.as_deref().map(|n| repos::id_of(&tx.db, &project, n)).transpose()?;
                    tx.db
                        .execute(
                            "UPDATE cards SET repo_id = ?2 WHERE id = ?1",
                            params![card.id, repo_id],
                        )
                        .map_err(db)?;
                    changed(&mut changes, "repo", json!(card.repo), json!(name));
                    card.repo = name;
                }
            }
            if !changes.is_empty() {
                save(&tx.db, &mut card, now)?;
                record_card(tx, actor, "card.updated", &card, Value::Object(changes), now)?;
            }
            Ok(card)
        })
    }

    /// `tip` is the card's branch as it stands, recorded as `validated_sha` on a validation.
    pub fn move_card(
        &self,
        actor: &Actor,
        id: CardId,
        to: Status,
        position: Option<f64>,
        tip: Option<&str>,
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = load(&tx.db, id)?;
            let facts = MoveFacts {
                active_run: active_run(&tx.db, id)?,
                open_sub_cards: open_sub_cards(&tx.db, id)?,
                tip: tip.map(str::to_owned),
                settings: settings::load(&tx.db)?,
                author_harness: author_harness(&tx.db, id)?,
            };
            let effect = rules::check_move(actor, &card, to, &facts)?;
            if position.is_some_and(|p| !p.is_finite()) {
                return Err(Error::Invalid("a position is a finite number".into()));
            }
            let from = card.status;
            if from == to {
                if let Some(position) = position
                    && position != card.position
                {
                    let data = json!({"position": {"from": card.position, "to": position}});
                    card.position = position;
                    save(&tx.db, &mut card, now)?;
                    record_card(tx, actor, "card.updated", &card, data, now)?;
                }
                return Ok(card);
            }
            place(&tx.db, &mut card, to)?;
            card.position = position.unwrap_or(card.position);
            if effect.new_entry {
                new_entry(&mut card, now);
            }
            if to == Status::Review {
                clear_review(&mut card);
                // The author hands the card over again: the return that sent it back is settled,
                // and the tile shows the latest truth alone (a validation clears it too).
                card.returned_cause = None;
            }
            let validator = card.validated_by.clone();
            let mut left_open = None;
            if effect.reopens {
                // A card the forge still holds: the address leaves it, and is said once.
                let address = card.pull_request.take();
                left_open = address.filter(|_| card.merged_sha.is_none());
                clear_validation(&mut card);
                clear_review(&mut card);
                // A reopened card is to be merged again. The journal keeps `card.merged`.
                card.merged_sha = None;
                card.merged_at = None;
            }
            if effect.validates {
                card.validated_by = Some(actor.label());
                card.validated_at = Some(now);
                card.validated_sha = facts.tip.clone();
                card.delegated = effect.delegated;
                card.returned_cause = None;
            }
            if effect.thaws {
                card.frozen = None;
            }
            save(&tx.db, &mut card, now)?;
            let (kind, data) = if effect.validates {
                let data = json!({"from": from, "sha": facts.tip, "delegated": effect.delegated,
                                  "warning": effect.warning});
                ("card.validated", data)
            } else if effect.reopens {
                ("card.reopened", json!({"to": to, "was_validated_by": validator}))
            } else {
                ("card.moved", json!({"from": from, "to": to, "by_claim": false}))
            };
            record_card(tx, actor, kind, &card, data, now)?;
            if let Some(url) = left_open {
                let body = format!(
                    "The card is reopened. Its pull request is still open on the forge, and can \
                     still be merged there: {url}"
                );
                comments::insert(&tx.db, id, &Actor::System.label(), None, &body, now)?;
            }
            if effect.thaws {
                let data = json!({"auto": false, "how": "validated"});
                record_card(tx, actor, "card.unfrozen", &card, data, now)?;
            }
            // A gesture is met when the user closes it, merged or not (plan §8).
            if effect.validates && card.gesture_for.is_some() {
                thaw_met(tx, now)?;
            }
            Ok(card)
        })
    }

    /// The user or the lead takes the card for themselves.
    pub fn take_card(&self, actor: &Actor, id: CardId, now: Timestamp) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = load(&tx.db, id)?;
            rules::check_take(actor, &card)?;
            let from = card.status;
            let assignee = Some(actor.label());
            let before = card.assignee.clone();
            if before == assignee && from == Status::InProgress {
                return Ok(card);
            }
            card.assignee.clone_from(&assignee);
            place(&tx.db, &mut card, Status::InProgress)?;
            save(&tx.db, &mut card, now)?;
            if before != assignee {
                let data = json!({"assignee": {"from": before, "to": assignee}});
                record_card(tx, actor, "card.updated", &card, data, now)?;
            }
            if from != Status::InProgress {
                let data = json!({"from": from, "to": Status::InProgress, "by_claim": false});
                record_card(tx, actor, "card.moved", &card, data, now)?;
            }
            Ok(card)
        })
    }

    /// `approve` records `tip`, the commit that was read; `changes` writes the comment, sends the card
    /// back to its author and counts the round.
    pub fn review_card(
        &self,
        actor: &Actor,
        id: CardId,
        verdict: Verdict,
        comment: Option<&str>,
        tip: Option<&str>,
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = load(&tx.db, id)?;
            let author = author_harness(&tx.db, id)?;
            let settings = settings::load(&tx.db)?;
            rules::check_review(actor, &card, verdict, comment, author.as_deref(), &settings)?;
            let harness = match actor {
                Actor::Agent { harness, .. } => Some(harness.clone()),
                _ => None,
            };
            card.reviewed_by = Some(actor.label());
            card.reviewed_harness.clone_from(&harness);
            match verdict {
                Verdict::Approve => {
                    card.review_state = Some(ReviewState::Approved);
                    card.approved_sha = tip.map(str::to_owned);
                }
                Verdict::Changes => {
                    card.review_state = Some(ReviewState::ChangesRequested);
                    card.approved_sha = None;
                    place(&tx.db, &mut card, Status::InProgress)?;
                    card.rework_rounds += 1;
                    new_entry(&mut card, now);
                }
            }
            save(&tx.db, &mut card, now)?;
            let mut names = Vec::new();
            if let Some(body) = comment.filter(|c| !c.trim().is_empty()) {
                let said = comments::insert(&tx.db, id, &actor.label(), run_of(actor), body, now)?;
                names = mentions::note_comment(&tx.db, id, said, &actor.label(), body, now)?;
            }
            let mut data = json!({"verdict": verdict, "sha": tip, "harness": harness});
            if !names.is_empty() {
                data["mentions"] = json!(names);
            }
            record_card(tx, actor, "card.reviewed", &card, data, now)?;
            Ok(card)
        })
    }

    pub fn freeze_card(
        &self,
        actor: &Actor,
        id: CardId,
        new: &NewFreeze,
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = load(&tx.db, id)?;
            freeze(tx, actor, &mut card, new, Meets::Replace, now)?;
            Ok(card)
        })
    }

    pub fn unfreeze_card(&self, actor: &Actor, id: CardId, now: Timestamp) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = load(&tx.db, id)?;
            rules::check_unfreeze(actor, &card)?;
            card.frozen = None;
            save(&tx.db, &mut card, now)?;
            let data = json!({"auto": false, "how": "hand"});
            record_card(tx, actor, "card.unfrozen", &card, data, now)?;
            Ok(card)
        })
    }

    pub fn relaunch_card(&self, actor: &Actor, id: CardId, now: Timestamp) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = load(&tx.db, id)?;
            rules::check_relaunch(actor, &card, active_run(&tx.db, id)?.is_some())?;
            new_entry(&mut card, now);
            card.rework_rounds = 0;
            save(&tx.db, &mut card, now)?;
            let data = json!({"entry_seq": card.entry_seq});
            record_card(tx, actor, "card.relaunched", &card, data, now)?;
            Ok(card)
        })
    }

    pub fn archive_card(&self, actor: &Actor, id: CardId, now: Timestamp) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = load(&tx.db, id)?;
            let open = !open_sub_cards(&tx.db, id)?.is_empty();
            rules::check_archive(actor, &card, open, active_run(&tx.db, id)?.is_some())?;
            card.archived_at = Some(now);
            save(&tx.db, &mut card, now)?;
            record_card(tx, actor, "card.archived", &card, json!({}), now)?;
            Ok(card)
        })
    }

    /// Accepts or dismisses a proposal; the card stays where it is.
    pub fn triage_proposal(
        &self,
        actor: &Actor,
        id: CardId,
        accept: bool,
        note: Option<&str>,
        now: Timestamp,
    ) -> Result<Card, Error> {
        self.mutate(|tx| {
            let mut card = load(&tx.db, id)?;
            rules::check_triage(actor, &card)?;
            let (proposal, kind) = if accept {
                (Proposal::Accepted, "proposal.accepted")
            } else {
                (Proposal::Dismissed, "proposal.dismissed")
            };
            card.proposal = Some(proposal);
            save(&tx.db, &mut card, now)?;
            let project = Some(card.project_id);
            record(tx, actor, run_of(actor), kind, project, Some(id), json!({"note": note}), now)?;
            Ok(card)
        })
    }
}
