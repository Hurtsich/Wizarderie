//! The one row of `lead`: its session, and how far it has been told.

use rusqlite::{Connection, params};
use serde_json::json;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, EventId, Timestamp};

use crate::record::record;
use crate::{Store, db};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadState {
    pub harness: Option<String>,
    pub session: Option<String>,
    /// The last event the lead was told about.
    pub cursor: EventId,
}

fn load(conn: &Connection) -> Result<LeadState, Error> {
    conn.query_row("SELECT harness, session, cursor FROM lead WHERE id = 1", [], |row| {
        Ok(LeadState { harness: row.get(0)?, session: row.get(1)?, cursor: row.get(2)? })
    })
    .map_err(db)
}

impl Store {
    pub fn lead_state(&self) -> Result<LeadState, Error> {
        self.read(load)
    }

    pub fn set_lead_session(
        &self,
        harness: &str,
        session: &str,
        now: Timestamp,
    ) -> Result<(), Error> {
        self.mutate(|tx| {
            let before = load(&tx.db)?;
            if before.harness.as_deref() == Some(harness)
                && before.session.as_deref() == Some(session)
            {
                return Ok(());
            }
            tx.db
                .execute(
                    "UPDATE lead SET harness = ?1, session = ?2, updated_at = ?3 WHERE id = 1",
                    params![harness, session, now],
                )
                .map_err(db)?;
            let data = json!({"harness": harness, "session": session});
            record(tx, &Actor::Lead, None, "lead.session", None, None, data, now)
        })
    }

    /// Never backwards. Not journaled (plan §6.3).
    pub fn set_lead_cursor(&self, cursor: EventId, now: Timestamp) -> Result<(), Error> {
        self.mutate(|tx| {
            tx.db
                .execute(
                    "UPDATE lead SET cursor = ?1, updated_at = ?2 WHERE id = 1 AND cursor < ?1",
                    params![cursor, now],
                )
                .map_err(db)?;
            Ok(())
        })
    }
}
