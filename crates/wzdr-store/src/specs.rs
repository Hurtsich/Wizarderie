//! A project's specification: every version whole, the current one named by `projects.spec_version`
//! (plan I3 §8).

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, NewSpec, Project, Spec, SpecVersion, Timestamp};
use wzdr_core::rules;

use crate::projects::load;
use crate::record::record;
use crate::{Store, db};

fn spec_from_row(slug: &str, row: &Row<'_>) -> rusqlite::Result<Spec> {
    Ok(Spec {
        project: slug.to_owned(),
        version: row.get("version")?,
        text: row.get("text")?,
        note: row.get("note")?,
        author: row.get("author")?,
        created_at: row.get("created_at")?,
    })
}

/// What a project that has no version reads: version 0, empty, at the project's creation instant.
fn none_yet(project: &Project) -> Spec {
    Spec {
        project: project.slug.clone(),
        version: 0,
        text: String::new(),
        note: String::new(),
        author: "system".to_owned(),
        created_at: project.created_at,
    }
}

fn version_of(conn: &Connection, project: &Project, version: u32) -> Result<Spec, Error> {
    conn.query_row(
        "SELECT version, text, note, author, created_at FROM project_specs
         WHERE project_id = ?1 AND version = ?2",
        params![project.id, version],
        |row| spec_from_row(&project.slug, row),
    )
    .optional()
    .map_err(db)?
    .ok_or_else(|| {
        Error::NotFound(format!(
            "there is no version {version} of the specification of project `{}`",
            project.slug
        ))
    })
}

fn current(conn: &Connection, project: &Project) -> Result<Spec, Error> {
    if project.spec_version == 0 {
        return Ok(none_yet(project));
    }
    version_of(conn, project, project.spec_version)
}

impl Store {
    /// The current version; version 0, empty, when the project has none.
    pub fn spec(&self, slug: &str) -> Result<Spec, Error> {
        self.read(|conn| {
            let project = load(conn, slug)?;
            current(conn, &project)
        })
    }

    pub fn spec_at(&self, slug: &str, version: u32) -> Result<Spec, Error> {
        self.read(|conn| {
            let project = load(conn, slug)?;
            if version == 0 && project.spec_version == 0 {
                return Ok(none_yet(&project));
            }
            version_of(conn, &project, version)
        })
    }

    /// Every version, newest first: never a text.
    pub fn spec_versions(&self, slug: &str) -> Result<Vec<SpecVersion>, Error> {
        self.read(|conn| {
            let project = load(conn, slug)?;
            let mut statement = conn
                .prepare(
                    "SELECT version, note, author, created_at FROM project_specs
                     WHERE project_id = ?1 ORDER BY version DESC",
                )
                .map_err(db)?;
            let rows = statement
                .query_map([project.id], |row| {
                    Ok(SpecVersion {
                        version: row.get("version")?,
                        note: row.get("note")?,
                        author: row.get("author")?,
                        created_at: row.get("created_at")?,
                    })
                })
                .map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    /// Save a text on top of the current version, from the version it was written from. A text equal
    /// to the current one (its end trimmed) writes nothing and answers the current version.
    pub fn save_spec(
        &self,
        actor: &Actor,
        slug: &str,
        new: &NewSpec,
        now: Timestamp,
    ) -> Result<Spec, Error> {
        self.mutate(|tx| {
            let project = load(&tx.db, slug)?;
            rules::check_spec(actor, &project, new)?;
            let latest = current(&tx.db, &project)?;
            let text = new.text.trim_end();
            if text == latest.text {
                return Ok(latest);
            }
            let version = project.spec_version + 1;
            tx.db
                .execute(
                    "INSERT INTO project_specs (project_id, version, text, note, author, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![project.id, version, text, new.note, actor.label(), now],
                )
                .map_err(db)?;
            tx.db
                .execute(
                    "UPDATE projects SET spec_version = ?2 WHERE id = ?1",
                    params![project.id, version],
                )
                .map_err(db)?;
            let data = json!({"slug": slug, "version": version, "note": new.note});
            record(tx, actor, None, "project.spec_revised", Some(project.id), None, data, now)?;
            version_of(&tx.db, &load(&tx.db, slug)?, version)
        })
    }
}
