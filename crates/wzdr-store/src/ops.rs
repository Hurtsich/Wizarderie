//! What the operations pages read, and the one thing kept for them: the last reading of each quota
//! window (plan I4 §6.1).

use std::collections::BTreeSet;

use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde_json::json;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, CardId, Event, EventId, ProjectId, Request, Run, Timestamp};
use wzdr_core::ops::{
    MAX_PERF_CARDS, MAX_PERF_RUNS, QuotaReading, QuotaSource, QuotaWindow, quota_changed,
};
use wzdr_core::snapshot::RunBrief;

use crate::record::record;
use crate::{Store, cards, column_required, db, facts, requests, runs, word};

/// The events one call of [`Store::events_page`] gives at most.
const MAX_EVENTS_PAGE: usize = 1000;

/// Which events a page of the journal shows; every member set narrows it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EventFilter {
    /// Only the events before this one.
    pub before: Option<EventId>,
    /// A kind, or a family written with its dot: `run.`.
    pub kind: Option<String>,
    pub card: Option<CardId>,
    pub project: Option<ProjectId>,
    pub actor: Option<String>,
    pub limit: usize,
}

/// The rows `ops::performance` is computed from.
#[derive(Debug, Clone, PartialEq)]
pub struct PerformanceFacts {
    pub cards: Vec<wzdr_core::model::Card>,
    pub runs: Vec<Run>,
    pub requests: Vec<Request>,
    /// A cap cut a read.
    pub truncated: bool,
}

fn rows<T>(
    conn: &Connection,
    sql: &str,
    values: impl rusqlite::Params,
    from_row: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>, Error> {
    let mut statement = conn.prepare(sql).map_err(db)?;
    let rows = statement.query_map(values, from_row).map_err(db)?;
    rows.collect::<Result<_, _>>().map_err(db)
}

/// Keeps `cap` of the rows read, and says whether there were more.
fn cut<T>(rows: &mut Vec<T>, cap: usize) -> bool {
    let more = rows.len() > cap;
    rows.truncate(cap);
    more
}

/// One more than `cap`, to know that a read was cut.
fn over(cap: usize) -> i64 {
    i64::try_from(cap.saturating_add(1)).unwrap_or(i64::MAX)
}

fn window(row: &Row<'_>) -> rusqlite::Result<QuotaWindow> {
    Ok(QuotaWindow {
        harness: row.get("harness")?,
        name: row.get("name")?,
        label: row.get("label")?,
        used: row.get("used")?,
        reset_at: row.get("reset_at")?,
        status: row.get("status")?,
        source: column_required(row, "source")?,
        read_at: row.get("read_at")?,
    })
}

impl Store {
    /// Keeps `reading` when `ops::quota_changed` says so: the row, and the event `harness.quota`.
    /// `true`: kept.
    pub fn record_quota(
        &self,
        harness: &str,
        reading: &QuotaReading,
        source: QuotaSource,
        now: Timestamp,
    ) -> Result<bool, Error> {
        // A share is 0 to 1; one that is no number is not told.
        let used = reading.used.filter(|u| !u.is_nan()).map(|u| u.clamp(0.0, 1.0));
        let reading = QuotaReading { used, ..reading.clone() };
        self.mutate(|tx| {
            let known = tx
                .db
                .query_row(
                    "SELECT * FROM quota_windows WHERE harness = ?1 AND name = ?2",
                    params![harness, reading.name],
                    window,
                )
                .optional()
                .map_err(db)?;
            if !quota_changed(known.as_ref(), &reading) {
                return Ok(false);
            }
            tx.db
                .execute(
                    "INSERT OR REPLACE INTO quota_windows
                       (harness, name, label, used, reset_at, status, source, read_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        harness,
                        reading.name,
                        reading.label,
                        reading.used,
                        reading.reset_at,
                        reading.status,
                        word(&source)?,
                        now
                    ],
                )
                .map_err(db)?;
            let data = json!({
                "harness": harness,
                "name": reading.name,
                "used": reading.used,
                "reset_at": reading.reset_at,
                "status": reading.status,
                "source": source,
            });
            record(tx, &Actor::System, None, "harness.quota", None, None, data, now)?;
            Ok(true)
        })
    }

    /// By harness, then by name.
    pub fn quota_windows(&self) -> Result<Vec<QuotaWindow>, Error> {
        self.read(|conn| {
            rows(conn, "SELECT * FROM quota_windows ORDER BY harness, name", [], window)
        })
    }

    /// The sum of the costs of the ended runs of `card` that hold `session`; none when none gave one.
    pub fn session_cost(&self, card: CardId, session: &str) -> Result<Option<f64>, Error> {
        self.read(|conn| {
            conn.query_row(
                "SELECT sum(cost_usd) FROM runs
                 WHERE card_id = ?1 AND session = ?2 AND ended_at IS NOT NULL",
                params![card, session],
                |row| row.get(0),
            )
            .map_err(db)
        })
    }

    /// Runs that failed and are counted, ended since `since`, newest first.
    pub fn failed_runs_since(
        &self,
        since: Timestamp,
        limit: usize,
    ) -> Result<Vec<RunBrief>, Error> {
        self.read(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {} FROM runs WHERE outcome = 'failed' AND ended_at >= ?1
                     ORDER BY ended_at DESC, id DESC",
                    runs::COLUMNS
                ))
                .map_err(db)?;
            let found = statement.query_map([since], runs::from_row).map_err(db)?;
            // Which causes are counted is `EndCause::counted`'s to say: no list of them here.
            found
                .filter(|run| run.as_ref().map_or(true, |r| r.cause.is_some_and(|c| c.counted())))
                .take(limit)
                .map(|run| run.map(facts::brief).map_err(db))
                .collect()
        })
    }

    /// Runs with a harness that started in `[from, to)`, newest first, `limit` at most: the caller
    /// asks for one more than its cap to know that the read was cut.
    pub fn runs_started_between(
        &self,
        from: Timestamp,
        to: Timestamp,
        limit: usize,
    ) -> Result<Vec<Run>, Error> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.read(|conn| {
            let sql = format!(
                "SELECT {} FROM runs
                 WHERE started_at >= ?1 AND started_at < ?2 AND harness IS NOT NULL
                 ORDER BY started_at DESC, id DESC LIMIT ?3",
                runs::COLUMNS
            );
            rows(conn, &sql, params![from, to, limit], runs::from_row)
        })
    }

    /// What `ops::performance` reads for `[from, to)`, cut at the caps of `ops`: the cards merged or
    /// validated in it, every run of those cards, the runs that started or ended in it, the work
    /// runs behind a review that started in it, the requests answered in it.
    pub fn performance_facts(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<PerformanceFacts, Error> {
        // The newest cards first; `?3` is the number of them.
        const PICKED: &str = "FROM cards
            WHERE (merged_at >= ?1 AND merged_at < ?2) OR (validated_at >= ?1 AND validated_at < ?2)
            ORDER BY max(coalesce(merged_at, 0), coalesce(validated_at, 0)) DESC, id DESC LIMIT ?3";
        self.read(|conn| {
            let sql = format!("SELECT {} {PICKED}", cards::COLUMNS);
            let mut picked =
                rows(conn, &sql, params![from, to, over(MAX_PERF_CARDS)], cards::from_row)?;
            let mut truncated = cut(&mut picked, MAX_PERF_CARDS);

            let cap = i64::try_from(MAX_PERF_CARDS).unwrap_or(i64::MAX);
            let sql = format!(
                "SELECT {} FROM runs
                 WHERE card_id IN (SELECT id {PICKED})
                    OR (started_at >= ?1 AND started_at < ?2)
                    OR (ended_at >= ?1 AND ended_at < ?2)
                    OR (kind = 'work' AND card_id IN (SELECT card_id FROM runs
                          WHERE kind = 'review' AND started_at >= ?1 AND started_at < ?2))
                 ORDER BY id DESC LIMIT ?4",
                runs::COLUMNS
            );
            let values = params![from, to, cap, over(MAX_PERF_RUNS)];
            let mut found = rows(conn, &sql, values, runs::from_row)?;
            truncated |= cut(&mut found, MAX_PERF_RUNS);

            let sql = format!(
                "SELECT {} FROM requests WHERE answered_at >= ?1 AND answered_at < ?2 ORDER BY id",
                requests::COLUMNS
            );
            let answered = rows(conn, &sql, params![from, to], requests::from_row)?;
            Ok(PerformanceFacts { cards: picked, runs: found, requests: answered, truncated })
        })
    }

    /// The journal backwards: the events before `filter.before` that pass the filter, newest first.
    pub fn events_page(&self, filter: &EventFilter) -> Result<Vec<Event>, Error> {
        let mut clauses: Vec<String> = Vec::new();
        let mut values: Vec<Sql> = Vec::new();
        let mut narrow = |clause: &str, value: Sql| {
            values.push(value);
            clauses.push(format!("{clause} ?{}", values.len()));
        };
        if let Some(before) = filter.before {
            narrow("id <", before.into());
        }
        match &filter.kind {
            // A range, not `LIKE`: it reads the index, and `_` is no wildcard. `/` follows `.`.
            Some(family) if family.ends_with('.') => {
                let stem = &family[..family.len() - 1];
                narrow("kind >=", family.clone().into());
                narrow("kind <", format!("{stem}/").into());
            }
            Some(kind) => narrow("kind =", kind.clone().into()),
            None => {}
        }
        if let Some(card) = filter.card {
            narrow("card_id =", card.into());
        }
        if let Some(project) = filter.project {
            narrow("project_id =", project.into());
        }
        if let Some(actor) = &filter.actor {
            narrow("actor =", actor.clone().into());
        }
        let limit = filter.limit.min(MAX_EVENTS_PAGE);
        values.push(i64::try_from(limit).unwrap_or(i64::MAX).into());
        let narrowed = match clauses.is_empty() {
            true => String::new(),
            false => format!("WHERE {}", clauses.join(" AND ")),
        };
        let sql = format!(
            "SELECT id, at, actor, run_id, kind, project_id, card_id, data FROM events {narrowed}
             ORDER BY id DESC LIMIT ?{}",
            values.len()
        );
        self.read(|conn| rows(conn, &sql, params_from_iter(values), facts::event))
    }

    /// Distinct event families present in the entire journal, each written with its dot (`run.`), sorted.
    pub fn event_families(&self) -> Result<Vec<String>, Error> {
        self.read(|conn| {
            let kinds =
                rows(conn, "SELECT DISTINCT kind FROM events", [], |row| row.get::<_, String>(0))?;
            let mut families = BTreeSet::new();
            for kind in kinds {
                let family = match kind.find('.') {
                    Some(dot) => kind[..=dot].to_string(),
                    None => kind,
                };
                families.insert(family);
            }
            Ok(families.into_iter().collect())
        })
    }

    /// None on a board with an empty journal.
    pub fn first_event_at(&self) -> Result<Option<Timestamp>, Error> {
        self.read(|conn| {
            conn.query_row("SELECT at FROM events ORDER BY id LIMIT 1", [], |row| row.get(0))
                .optional()
                .map_err(db)
        })
    }
}
