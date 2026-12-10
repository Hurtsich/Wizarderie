//! What somebody waits for from the user.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;
use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, Card, CardId, NewFreeze, NewRequest, Request, RequestAnswer, RequestId, Timestamp,
};
use wzdr_core::rules::{self, MAX_REASON};

use crate::record::{record_card, run_of};
use crate::{Store, cards, column_json, column_required, db, json as to_json, word};

const COLUMNS: &str = "id, card_id, kind, text, options, asked_by, run_id, asked_at, answer,
                       answered_by, answered_at, withdrawn_at";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Request> {
    Ok(Request {
        id: row.get("id")?,
        card_id: row.get("card_id")?,
        kind: column_required(row, "kind")?,
        text: row.get("text")?,
        options: column_json(row, "options")?.unwrap_or_default(),
        asked_by: row.get("asked_by")?,
        run_id: row.get("run_id")?,
        asked_at: row.get("asked_at")?,
        answer: column_json(row, "answer")?,
        answered_by: row.get("answered_by")?,
        answered_at: row.get("answered_at")?,
        withdrawn_at: row.get("withdrawn_at")?,
    })
}

fn load(conn: &Connection, id: RequestId) -> Result<Request, Error> {
    conn.query_row(&format!("SELECT {COLUMNS} FROM requests WHERE id = ?1"), [id], from_row)
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("there is no request {id}")))
}

/// The card of a request that is about to be closed: nothing changes on an archived one (plan §7.2).
fn card_of(conn: &Connection, request: &Request) -> Result<Card, Error> {
    let card = cards::load(conn, request.card_id)?;
    if card.archived_at.is_some() {
        return Err(Error::Conflict(format!(
            "card {} is archived: nothing on it changes any more",
            card.id
        )));
    }
    Ok(card)
}

impl Store {
    /// With `freeze`, the card also waits for the answer.
    pub fn ask(
        &self,
        actor: &Actor,
        card: CardId,
        new: &NewRequest,
        now: Timestamp,
    ) -> Result<Request, Error> {
        self.mutate(|tx| {
            let mut card = cards::load(&tx.db, card)?;
            rules::check_ask(actor, &card, new)?;
            tx.db
                .execute(
                    "INSERT INTO requests (card_id, kind, text, options, asked_by, run_id, asked_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        card.id,
                        word(&new.kind)?,
                        new.text,
                        to_json(&new.options)?,
                        actor.label(),
                        run_of(actor),
                        now
                    ],
                )
                .map_err(db)?;
            let request = load(&tx.db, tx.db.last_insert_rowid())?;
            let data = json!({"id": request.id, "kind": request.kind, "text": request.text});
            record_card(tx, actor, "request.asked", &card, data, now)?;
            if new.freeze {
                let freeze = NewFreeze {
                    reason: new.text.trim().chars().take(MAX_REASON).collect(),
                    until_cards: Vec::new(),
                    until_request: Some(request.id),
                };
                cards::freeze(tx, actor, &mut card, &freeze, now)?;
            }
            Ok(request)
        })
    }

    pub fn answer(
        &self,
        actor: &Actor,
        id: RequestId,
        answer: &RequestAnswer,
        now: Timestamp,
    ) -> Result<Request, Error> {
        self.mutate(|tx| {
            let request = load(&tx.db, id)?;
            rules::check_answer(actor, &request, answer)?;
            let card = card_of(&tx.db, &request)?;
            tx.db
                .execute(
                    "UPDATE requests SET answer = ?2, answered_by = ?3, answered_at = ?4
                     WHERE id = ?1",
                    params![id, to_json(answer)?, actor.label(), now],
                )
                .map_err(db)?;
            let data = json!({"id": id, "answer": answer});
            record_card(tx, actor, "request.answered", &card, data, now)?;
            cards::thaw_met(tx, now)?;
            load(&tx.db, id)
        })
    }

    pub fn withdraw(&self, actor: &Actor, id: RequestId, now: Timestamp) -> Result<Request, Error> {
        self.mutate(|tx| {
            let request = load(&tx.db, id)?;
            rules::check_withdraw(actor, &request)?;
            let card = card_of(&tx.db, &request)?;
            tx.db
                .execute("UPDATE requests SET withdrawn_at = ?2 WHERE id = ?1", params![id, now])
                .map_err(db)?;
            record_card(tx, actor, "request.withdrawn", &card, json!({"id": id}), now)?;
            cards::thaw_met(tx, now)?;
            load(&tx.db, id)
        })
    }

    /// Oldest first; of one card or of all.
    pub fn requests(&self, card: Option<CardId>, open_only: bool) -> Result<Vec<Request>, Error> {
        self.read(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM requests
                     WHERE (?1 IS NULL OR card_id = ?1)
                       AND (NOT ?2 OR (answered_at IS NULL AND withdrawn_at IS NULL))
                     ORDER BY id"
                ))
                .map_err(db)?;
            let rows = statement.query_map(params![card, open_only], from_row).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }
}
