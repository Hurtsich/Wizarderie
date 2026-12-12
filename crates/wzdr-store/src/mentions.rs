//! The comments that name the user, until the user has read them (plan §9).

use rusqlite::{Connection, params};
use wzdr_core::error::Error;
use wzdr_core::mentions;
use wzdr_core::model::{Actor, CardId, CommentId, Mention, Timestamp};
use wzdr_core::rules;

use crate::record::{record, run_of};
use crate::{Store, cards, db};

/// What a comment written by `author` names — the author never — and, for the user, a row to read.
/// Called on the two paths that write a comment for somebody: `Store::comment` and a verdict's.
pub(crate) fn note_comment(
    conn: &Connection,
    card: CardId,
    comment: CommentId,
    author: &str,
    body: &str,
    now: Timestamp,
) -> Result<Vec<&'static str>, Error> {
    let names: Vec<&'static str> =
        mentions::parse(body).into_iter().filter(|name| *name != author).collect();
    if names.contains(&"user") {
        conn.execute(
            "INSERT INTO mentions (comment_id, card_id, created_at) VALUES (?1, ?2, ?3)",
            params![comment, card, now],
        )
        .map_err(db)?;
    }
    Ok(names)
}

/// The first 200 characters of a comment.
const EXCERPT: usize = 200;

impl Store {
    /// Newest first.
    pub fn unread_mentions(&self) -> Result<Vec<Mention>, Error> {
        self.read(|conn| {
            let mut statement = conn
                .prepare(
                    "SELECT m.id, m.comment_id, m.card_id, c.author, substr(c.body, 1, ?1), m.created_at
                     FROM mentions m JOIN comments c ON c.id = m.comment_id
                     WHERE m.read_at IS NULL ORDER BY m.created_at DESC, m.id DESC",
                )
                .map_err(db)?;
            let rows = statement
                .query_map([EXCERPT as i64], |row| {
                    Ok(Mention {
                        id: row.get(0)?,
                        comment_id: row.get(1)?,
                        card_id: row.get(2)?,
                        author: row.get(3)?,
                        excerpt: row.get(4)?,
                        created_at: row.get(5)?,
                    })
                })
                .map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    /// Marks the unread mentions of the card, or all of them, read; the journal hears of it only when
    /// there was something to read.
    pub fn read_mentions(
        &self,
        actor: &Actor,
        card: Option<CardId>,
        now: Timestamp,
    ) -> Result<u32, Error> {
        rules::check_read_mentions(actor)?;
        self.mutate(|tx| {
            let on = card.map(|id| cards::load(&tx.db, id)).transpose()?;
            let count = tx
                .db
                .execute(
                    "UPDATE mentions SET read_at = ?1
                     WHERE read_at IS NULL AND (?2 IS NULL OR card_id = ?2)",
                    params![now, card],
                )
                .map_err(db)?;
            let count = u32::try_from(count).unwrap_or(u32::MAX);
            if count > 0 {
                let project = on.as_ref().map(|c| c.project_id);
                let data = serde_json::json!({"count": count});
                record(tx, actor, run_of(actor), "mention.read", project, card, data, now)?;
            }
            Ok(count)
        })
    }
}
