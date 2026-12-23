//! What the dispatcher reads to decide, and the journal.

use rusqlite::{Connection, OptionalExtension, Params, Row, params};
use wzdr_core::error::Error;
use wzdr_core::model::{CardId, Event, EventId, RequestId, Role, Run, Settings, Timestamp};
use wzdr_core::snapshot::{CardFacts, RunBrief};

use crate::{Store, cards, column_json, db, roles, runs, settings};

/// How many ended runs of a harness say whether it is held (plan §8.3).
const RECENT_RUNS: u32 = 20;

/// The board as the database knows it: what needs git or a harness is the engine's to add.
#[derive(Debug, Clone, PartialEq)]
pub struct DispatchFacts {
    pub settings: Settings,
    pub roles: Vec<Role>,
    /// Every card that is not archived, by id.
    pub cards: Vec<CardFacts>,
    pub active: Vec<RunBrief>,
    /// For each harness that ever ran, its last ended runs, newest first.
    pub recent_by_harness: Vec<(String, Vec<RunBrief>)>,
    pub resumed_at: Vec<(String, Timestamp)>,
}

pub(crate) fn brief(run: Run) -> RunBrief {
    RunBrief {
        id: run.id,
        card: run.card_id,
        kind: run.kind,
        role: run.role,
        instance: run.instance,
        harness: run.harness,
        entry_seq: run.entry_seq,
        session: run.session,
        started_at: run.started_at,
        ended_at: run.ended_at,
        cause: run.cause,
        reset_at: run.reset_at,
        trial: run.trial,
    }
}

/// `clause` follows `FROM runs`.
fn briefs(conn: &Connection, clause: &str, values: impl Params) -> Result<Vec<RunBrief>, Error> {
    let mut statement =
        conn.prepare(&format!("SELECT {} FROM runs {clause}", runs::COLUMNS)).map_err(db)?;
    let rows = statement.query_map(values, runs::from_row).map_err(db)?;
    rows.map(|run| run.map(brief).map_err(db)).collect()
}

fn open_request(conn: &Connection, card: CardId) -> Result<Option<RequestId>, Error> {
    conn.query_row(
        "SELECT id FROM requests
         WHERE card_id = ?1 AND answered_at IS NULL AND withdrawn_at IS NULL ORDER BY id LIMIT 1",
        [card],
        |row| row.get(0),
    )
    .optional()
    .map_err(db)
}

fn card_facts(conn: &Connection) -> Result<Vec<CardFacts>, Error> {
    let mut statement = conn
        .prepare(&format!(
            "SELECT {} FROM cards WHERE archived_at IS NULL ORDER BY id",
            cards::COLUMNS
        ))
        .map_err(db)?;
    let rows = statement.query_map([], cards::from_row).map_err(db)?;
    rows.map(|card| {
        let card = card.map_err(db)?;
        Ok(CardFacts {
            runs: briefs(conn, "WHERE card_id = ?1 ORDER BY id DESC", [card.id])?,
            open_request: open_request(conn, card.id)?,
            branch_ahead: None,
            pull_request_detail: None,
            pull_request_reason: None,
            author_harness: cards::author_harness(conn, card.id)?,
            project_problem: None,
            card,
        })
    })
    .collect()
}

fn recent_by_harness(conn: &Connection) -> Result<Vec<(String, Vec<RunBrief>)>, Error> {
    let mut statement = conn
        .prepare("SELECT DISTINCT harness FROM runs WHERE harness IS NOT NULL ORDER BY harness")
        .map_err(db)?;
    let harnesses = statement.query_map([], |row| row.get::<_, String>(0)).map_err(db)?;
    harnesses
        .map(|harness| {
            let harness = harness.map_err(db)?;
            let recent = briefs(
                conn,
                "WHERE harness = ?1 AND ended_at IS NOT NULL ORDER BY ended_at DESC, id DESC LIMIT ?2",
                params![harness, RECENT_RUNS],
            )?;
            Ok((harness, recent))
        })
        .collect()
}

pub(crate) fn event(row: &Row<'_>) -> rusqlite::Result<Event> {
    Ok(Event {
        id: row.get("id")?,
        at: row.get("at")?,
        actor: row.get("actor")?,
        run_id: row.get("run_id")?,
        kind: row.get("kind")?,
        project_id: row.get("project_id")?,
        card_id: row.get("card_id")?,
        data: column_json(row, "data")?.unwrap_or_default(),
    })
}

/// The statement of `Store::events_between` for `kinds` kinds: `?1` and `?2` are the window, `?3` the
/// limit, `?4`… the kinds. Public for the test that asks SQLite which index serves it.
#[doc(hidden)]
// `+kind` keeps the planner on the window's index: the kinds are few, the window is what narrows.
pub fn events_between_sql(kinds: usize) -> String {
    let marks = (4..4 + kinds).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ");
    format!(
        "SELECT id, at, actor, run_id, kind, project_id, card_id, data FROM events
         WHERE at >= ?1 AND at <= ?2 AND +kind IN ({marks})
         ORDER BY at DESC, id DESC LIMIT ?3"
    )
}

impl Store {
    pub fn dispatch_facts(&self) -> Result<DispatchFacts, Error> {
        self.read(|conn| {
            Ok(DispatchFacts {
                settings: settings::load(conn)?,
                roles: roles::all(conn)?,
                cards: card_facts(conn)?,
                active: briefs(conn, "WHERE ended_at IS NULL ORDER BY id", [])?,
                recent_by_harness: recent_by_harness(conn)?,
                resumed_at: settings::resumed(conn)?,
            })
        })
    }

    /// The journal after `after`, ascending, `limit` rows at most.
    pub fn events_after(&self, after: EventId, limit: usize) -> Result<Vec<Event>, Error> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.read(|conn| {
            let mut statement = conn
                .prepare(
                    "SELECT id, at, actor, run_id, kind, project_id, card_id, data FROM events
                     WHERE id > ?1 ORDER BY id LIMIT ?2",
                )
                .map_err(db)?;
            let rows = statement.query_map(params![after, limit], event).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    /// 0 for an empty journal.
    pub fn last_event_id(&self) -> Result<EventId, Error> {
        self.read(|conn| {
            conn.query_row("SELECT coalesce(max(id), 0) FROM events", [], |row| row.get(0))
                .map_err(db)
        })
    }

    /// The events of `kinds` between two instants, oldest first; the newest `limit` when there are
    /// more.
    pub fn events_between(
        &self,
        from: Timestamp,
        to: Timestamp,
        kinds: &[&str],
        limit: usize,
    ) -> Result<Vec<Event>, Error> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.read(|conn| {
            let mut statement = conn.prepare(&events_between_sql(kinds.len())).map_err(db)?;
            let mut values: Vec<rusqlite::types::Value> =
                vec![from.into(), to.into(), limit.into()];
            values.extend(kinds.iter().map(|k| rusqlite::types::Value::from((*k).to_owned())));
            let rows =
                statement.query_map(rusqlite::params_from_iter(values), event).map_err(db)?;
            let mut events: Vec<Event> = rows.collect::<Result<_, _>>().map_err(db)?;
            events.reverse();
            Ok(events)
        })
    }

    /// The last `n` events, ascending.
    pub fn last_events(&self, n: usize) -> Result<Vec<Event>, Error> {
        let n = i64::try_from(n).unwrap_or(i64::MAX);
        self.read(|conn| {
            let mut statement = conn
                .prepare(
                    "SELECT id, at, actor, run_id, kind, project_id, card_id, data FROM events
                     ORDER BY id DESC LIMIT ?1",
                )
                .map_err(db)?;
            let rows = statement.query_map([n], event).map_err(db)?;
            let mut events: Vec<Event> = rows.collect::<Result<_, _>>().map_err(db)?;
            events.reverse();
            Ok(events)
        })
    }
}
