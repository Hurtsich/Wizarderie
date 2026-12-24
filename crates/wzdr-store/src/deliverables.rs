//! The deliverables of the projects (plan §14): what was delivered, and which version is current.
//! The files themselves are moved by the engine; this is the record they follow.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;
use wzdr_core::error::Error;
use wzdr_core::model::{ProjectId, Timestamp};
use wzdr_core::ports::{DeliverRequest, Deliverable};
use wzdr_core::rules;

use crate::record::record_card;
use crate::{Store, cards, db, projects};

const COLUMNS: &str = "id, project_id, domain, element, file, card_id, run_id, what, delivered_by, \
                       delivered_at, replaced_at";
const ORDER: &str = "ORDER BY domain, element, file, id";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Deliverable> {
    Ok(Deliverable {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        domain: row.get("domain")?,
        element: row.get("element")?,
        file: row.get("file")?,
        card_id: row.get("card_id")?,
        run_id: row.get("run_id")?,
        what: row.get("what")?,
        delivered_by: row.get("delivered_by")?,
        delivered_at: row.get("delivered_at")?,
        replaced_at: row.get("replaced_at")?,
        path: None,
        download: false,
    })
}

/// The current row of one file of an element.
fn current(
    conn: &Connection,
    project: ProjectId,
    domain: &str,
    element: &str,
    file: &str,
) -> Result<Option<Deliverable>, Error> {
    conn.query_row(
        &format!(
            "SELECT {COLUMNS} FROM deliverables WHERE project_id = ?1 AND domain = ?2
             AND element = ?3 AND file = ?4 AND replaced_at IS NULL"
        ),
        params![project, domain, element, file],
        from_row,
    )
    .optional()
    .map_err(db)
}

impl Store {
    /// Records `file` as the current one of its name in the element. Returns the new row, and the one
    /// of the same name it replaced.
    pub fn record_delivery(
        &self,
        request: &DeliverRequest,
        file: &str,
        now: Timestamp,
    ) -> Result<(Deliverable, Option<Deliverable>), Error> {
        self.mutate(|tx| {
            let card = cards::load(&tx.db, request.card)?;
            rules::check_deliver(&request.by, &card)?;
            let (project, domain, element) =
                (card.project_id, request.domain.as_str(), request.element.as_str());
            let mut replaced = current(&tx.db, project, domain, element, file)?;
            if let Some(old) = &mut replaced {
                tx.db
                    .execute(
                        "UPDATE deliverables SET replaced_at = ?2 WHERE id = ?1",
                        params![old.id, now],
                    )
                    .map_err(db)?;
                old.replaced_at = Some(now);
            }
            let delivered_by = request.by.label();
            tx.db
                .execute(
                    "INSERT INTO deliverables (project_id, domain, element, file, card_id, run_id,
                       what, delivered_by, delivered_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        project,
                        domain,
                        element,
                        file,
                        card.id,
                        request.run,
                        request.what,
                        delivered_by,
                        now
                    ],
                )
                .map_err(db)?;
            let new = Deliverable {
                id: tx.db.last_insert_rowid(),
                project_id: project,
                domain: domain.to_owned(),
                element: element.to_owned(),
                file: file.to_owned(),
                card_id: card.id,
                run_id: request.run,
                what: request.what.clone(),
                delivered_by,
                delivered_at: now,
                replaced_at: None,
                path: None,
                download: false,
            };
            let data = json!({"id": new.id, "domain": domain, "element": element, "file": file,
                              "replaced": replaced.as_ref().map(|old| old.id)});
            record_card(tx, &request.by, "deliverable.delivered", &card, data, now)?;
            Ok((new, replaced))
        })
    }

    /// The deliverables of a project; with `current_only`, without the replaced ones.
    pub fn deliverables(
        &self,
        project: &str,
        current_only: bool,
    ) -> Result<Vec<Deliverable>, Error> {
        self.read(|conn| {
            let project = projects::load(conn, project)?;
            let filter = if current_only { "AND replaced_at IS NULL" } else { "" };
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM deliverables WHERE project_id = ?1 {filter} {ORDER}"
                ))
                .map_err(db)?;
            let rows = statement.query_map([project.id], from_row).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    /// One row of the record.
    pub fn deliverable(&self, id: i64) -> Result<Option<Deliverable>, Error> {
        self.read(|conn| {
            conn.query_row(
                &format!("SELECT {COLUMNS} FROM deliverables WHERE id = ?1"),
                [id],
                from_row,
            )
            .optional()
            .map_err(db)
        })
    }

    /// Everything ever delivered in one element, replaced files included.
    pub fn element(
        &self,
        project: &str,
        domain: &str,
        element: &str,
    ) -> Result<Vec<Deliverable>, Error> {
        self.read(|conn| {
            let project = projects::load(conn, project)?;
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM deliverables
                     WHERE project_id = ?1 AND domain = ?2 AND element = ?3 {ORDER}"
                ))
                .map_err(db)?;
            let rows =
                statement.query_map(params![project.id, domain, element], from_row).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }
}
