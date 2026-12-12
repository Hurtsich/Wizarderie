//! The comments of a card.

use rusqlite::{Connection, params};
use serde_json::json;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, CardId, Comment, CommentId, RunId, Timestamp};
use wzdr_core::rules;

use crate::record::{record_card, run_of};
use crate::{Store, cards, db, mentions};

pub(crate) fn insert(
    conn: &Connection,
    card: CardId,
    author: &str,
    run: Option<RunId>,
    body: &str,
    now: Timestamp,
) -> Result<CommentId, Error> {
    conn.execute(
        "INSERT INTO comments (card_id, author, run_id, body, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![card, author, run, body, now],
    )
    .map_err(db)?;
    Ok(conn.last_insert_rowid())
}

impl Store {
    pub fn comment(
        &self,
        actor: &Actor,
        id: CardId,
        body: &str,
        now: Timestamp,
    ) -> Result<Comment, Error> {
        self.mutate(|tx| {
            let card = cards::load(&tx.db, id)?;
            rules::check_comment(actor, &card, body)?;
            let author = actor.label();
            let run_id = run_of(actor);
            let comment = insert(&tx.db, id, &author, run_id, body, now)?;
            let names = mentions::note_comment(&tx.db, id, comment, &author, body, now)?;
            let mut data = json!({"comment_id": comment});
            if !names.is_empty() {
                data["mentions"] = json!(names);
            }
            record_card(tx, actor, "card.commented", &card, data, now)?;
            Ok(Comment {
                id: comment,
                card_id: id,
                author,
                run_id,
                body: body.to_owned(),
                created_at: now,
            })
        })
    }

    /// Oldest first.
    pub fn comments(&self, id: CardId) -> Result<Vec<Comment>, Error> {
        self.read(|conn| {
            cards::load(conn, id)?;
            let mut statement = conn
                .prepare(
                    "SELECT id, card_id, author, run_id, body, created_at FROM comments
                     WHERE card_id = ?1 ORDER BY id",
                )
                .map_err(db)?;
            let rows = statement
                .query_map([id], |row| {
                    Ok(Comment {
                        id: row.get(0)?,
                        card_id: row.get(1)?,
                        author: row.get(2)?,
                        run_id: row.get(3)?,
                        body: row.get(4)?,
                        created_at: row.get(5)?,
                    })
                })
                .map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }
}
