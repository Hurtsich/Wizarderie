//! The rows of `settings`: what the board does, and the instants a suspension was lifted by hand.

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, Settings, Timestamp};
use wzdr_core::rules;

use crate::record::record;
use crate::{Store, db};

/// `harness.resumed.<id>` rows are facts the board keeps there, not settings (plan §8.3).
const RESUMED: &str = "harness.resumed.";

fn rows(conn: &Connection) -> Result<Vec<(String, String)>, Error> {
    let mut statement = conn.prepare("SELECT key, value FROM settings ORDER BY key").map_err(db)?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).map_err(db)?;
    rows.collect::<Result<_, _>>().map_err(db)
}

pub(crate) fn load(conn: &Connection) -> Result<Settings, Error> {
    let mut pairs = rows(conn)?;
    pairs.retain(|(key, _)| !key.starts_with(RESUMED));
    Settings::from_pairs(&pairs)
}

/// `(harness, instant)` of each suspension lifted by hand.
pub(crate) fn resumed(conn: &Connection) -> Result<Vec<(String, Timestamp)>, Error> {
    rows(conn)?
        .into_iter()
        .filter_map(|(key, value)| Some((key.strip_prefix(RESUMED)?.to_owned(), value)))
        .map(|(harness, value)| {
            let at = value.parse().map_err(|_| {
                Error::Internal(format!("the resume of `{harness}` holds no instant"))
            })?;
            Ok((harness, at))
        })
        .collect()
}

fn write(
    conn: &Connection,
    actor: &Actor,
    key: &str,
    value: &str,
    now: Timestamp,
) -> Result<(), Error> {
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value, updated_by, updated_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![key, value, actor.label(), now],
    )
    .map_err(db)?;
    Ok(())
}

impl Store {
    pub fn settings(&self) -> Result<Settings, Error> {
        self.read(load)
    }

    pub fn set_setting(
        &self,
        actor: &Actor,
        key: &str,
        value: &str,
        now: Timestamp,
    ) -> Result<Settings, Error> {
        self.mutate(|tx| {
            rules::check_admin(actor)?;
            Settings::check_value(key, value)?;
            let before: Option<String> = tx
                .db
                .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| row.get(0))
                .optional()
                .map_err(db)?;
            if before.as_deref() != Some(value) {
                write(&tx.db, actor, key, value, now)?;
                let data = json!({"key": key, "from": before, "to": value});
                record(tx, actor, None, "setting.changed", None, None, data, now)?;
            }
            load(&tx.db)
        })
    }

    /// Lifts a harness's suspension: what happened before `now` no longer holds it.
    pub fn note_harness_resumed(
        &self,
        actor: &Actor,
        harness: &str,
        now: Timestamp,
    ) -> Result<(), Error> {
        self.mutate(|tx| {
            rules::check_admin(actor)?;
            if harness.is_empty() {
                return Err(Error::Invalid("name the harness to resume".into()));
            }
            write(&tx.db, actor, &format!("{RESUMED}{harness}"), &now.to_string(), now)?;
            let data = json!({"harness": harness});
            record(tx, actor, None, "harness.resumed", None, None, data, now)
        })
    }
}
