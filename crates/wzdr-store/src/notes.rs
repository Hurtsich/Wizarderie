//! The user's notepad (plan §10.2). No event carries a note's text (GC18): they carry its id.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, Card, NewCard, Note, NoteId, Timestamp};
use wzdr_core::rules;

use crate::record::record;
use crate::{Store, cards, db};

const COLUMNS: &str = "id, text, created_by, created_at, card_id, closed_at";

/// A card's title, cut from the note's first line.
const TITLE: usize = 120;

fn from_row(row: &Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get("id")?,
        text: row.get("text")?,
        created_by: row.get("created_by")?,
        created_at: row.get("created_at")?,
        card_id: row.get("card_id")?,
        closed_at: row.get("closed_at")?,
    })
}

fn load(conn: &Connection, id: NoteId) -> Result<Note, Error> {
    conn.query_row(&format!("SELECT {COLUMNS} FROM notes WHERE id = ?1"), [id], from_row)
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("there is no note {id}")))
}

/// The note's first line that says something, cut at `TITLE` characters.
fn title_of(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    line.chars().take(TITLE).collect()
}

impl Store {
    pub fn add_note(&self, actor: &Actor, text: &str, now: Timestamp) -> Result<Note, Error> {
        rules::check_note(actor, text)?;
        self.mutate(|tx| {
            tx.db
                .execute(
                    "INSERT INTO notes (text, created_by, created_at) VALUES (?1, ?2, ?3)",
                    params![text, actor.label(), now],
                )
                .map_err(db)?;
            let note = load(&tx.db, tx.db.last_insert_rowid())?;
            record(tx, actor, None, "note.added", None, None, json!({"id": note.id}), now)?;
            Ok(note)
        })
    }

    /// Newest first.
    pub fn notes(&self, actor: &Actor, open_only: bool) -> Result<Vec<Note>, Error> {
        rules::check_notes(actor)?;
        self.read(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM notes WHERE (NOT ?1 OR closed_at IS NULL)
                     ORDER BY id DESC"
                ))
                .map_err(db)?;
            let rows = statement.query_map([open_only], from_row).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    /// The note becomes a card of the backlog — its text the description, the title given or the
    /// note's first line — created by `actor`; the note is closed and points at it.
    pub fn promote_note(
        &self,
        actor: &Actor,
        id: NoteId,
        project: &str,
        title: Option<&str>,
        now: Timestamp,
    ) -> Result<Card, Error> {
        rules::check_notes(actor)?;
        self.mutate(|tx| {
            let note = load(&tx.db, id)?;
            rules::check_note_open(&note)?;
            let title = title.map(str::trim).filter(|t| !t.is_empty());
            let new = NewCard {
                project: project.to_owned(),
                title: title.map_or_else(|| title_of(&note.text), str::to_owned),
                description: note.text.clone(),
                status: None,
                priority: None,
                assignee: None,
                reviewer: None,
                parent_id: None,
                proposal: false,
            };
            let card = cards::create_in(tx, actor, &new, now)?;
            tx.db
                .execute(
                    "UPDATE notes SET card_id = ?1, closed_at = ?2 WHERE id = ?3",
                    params![card.id, now, id],
                )
                .map_err(db)?;
            let data = json!({"id": id, "card": card.id});
            record(
                tx,
                actor,
                None,
                "note.promoted",
                Some(card.project_id),
                Some(card.id),
                data,
                now,
            )?;
            Ok(card)
        })
    }

    pub fn discard_note(&self, actor: &Actor, id: NoteId, now: Timestamp) -> Result<Note, Error> {
        rules::check_notes(actor)?;
        self.mutate(|tx| {
            let note = load(&tx.db, id)?;
            rules::check_note_open(&note)?;
            tx.db
                .execute("UPDATE notes SET closed_at = ?1 WHERE id = ?2", params![now, id])
                .map_err(db)?;
            record(tx, actor, None, "note.discarded", None, None, json!({"id": id}), now)?;
            load(&tx.db, id)
        })
    }
}
