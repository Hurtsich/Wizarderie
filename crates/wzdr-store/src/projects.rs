//! Projects: a git repository the board's cards are about.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Map, Value, json};
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, NewProject, Project, ProjectPatch, Timestamp};
use wzdr_core::rules;

use crate::record::record;
use crate::{Store, db};

const COLUMNS: &str = "id, slug, name, repo, main_branch, verify_cmd, created_at, archived_at";
const DEFAULT_BRANCH: &str = "main";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get("id")?,
        slug: row.get("slug")?,
        name: row.get("name")?,
        repo: row.get("repo")?,
        main_branch: row.get("main_branch")?,
        verify_cmd: row.get("verify_cmd")?,
        created_at: row.get("created_at")?,
        archived_at: row.get("archived_at")?,
    })
}

pub(crate) fn load(conn: &Connection, slug: &str) -> Result<Project, Error> {
    conn.query_row(&format!("SELECT {COLUMNS} FROM projects WHERE slug = ?1"), [slug], from_row)
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("there is no project `{slug}`: create it first")))
}

/// The slug names a folder under the tool's home: nothing but what the schema allows.
fn check_slug(slug: &str) -> Result<(), Error> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if slug.is_empty() || !slug.chars().all(allowed) {
        return Err(Error::Invalid(format!(
            "`{slug}` is not a project's slug: use a-z, 0-9 and `-`"
        )));
    }
    Ok(())
}

impl Store {
    pub fn create_project(
        &self,
        actor: &Actor,
        new: &NewProject,
        now: Timestamp,
    ) -> Result<Project, Error> {
        self.mutate(|tx| {
            rules::check_admin(actor)?;
            check_slug(&new.slug)?;
            let branch = new.main_branch.as_deref().filter(|b| !b.is_empty());
            tx.db
                .execute(
                    "INSERT INTO projects (slug, name, repo, main_branch, verify_cmd, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        new.slug,
                        new.name,
                        new.repo,
                        branch.unwrap_or(DEFAULT_BRANCH),
                        new.verify_cmd.as_deref().filter(|c| !c.is_empty()),
                        now
                    ],
                )
                .map_err(|e| match db(e) {
                    Error::Conflict(_) => Error::Conflict(format!(
                        "a project already has the slug `{}` or that repository: use another one",
                        new.slug
                    )),
                    other => other,
                })?;
            let project = load(&tx.db, &new.slug)?;
            let data = json!({"slug": project.slug, "name": project.name});
            record(tx, actor, None, "project.created", Some(project.id), None, data, now)?;
            Ok(project)
        })
    }

    pub fn update_project(
        &self,
        actor: &Actor,
        slug: &str,
        patch: &ProjectPatch,
        now: Timestamp,
    ) -> Result<Project, Error> {
        self.mutate(|tx| {
            rules::check_admin(actor)?;
            let mut project = load(&tx.db, slug)?;
            let mut changes = Map::new();
            let mut change = |field: &str, from: Value, to: Value| {
                changes.insert(field.to_owned(), json!({"from": from, "to": to}));
            };
            if let Some(name) = &patch.name
                && *name != project.name
            {
                change("name", json!(project.name), json!(name));
                project.name.clone_from(name);
            }
            if let Some(branch) = patch.main_branch.as_ref().filter(|b| !b.is_empty())
                && *branch != project.main_branch
            {
                change("main_branch", json!(project.main_branch), json!(branch));
                project.main_branch.clone_from(branch);
            }
            if let Some(command) = &patch.verify_cmd {
                let command = Some(command.clone()).filter(|c| !c.is_empty());
                if command != project.verify_cmd {
                    change("verify_cmd", json!(project.verify_cmd), json!(command));
                    project.verify_cmd = command;
                }
            }
            if changes.is_empty() {
                return Ok(project);
            }
            tx.db
                .execute(
                    "UPDATE projects SET name = ?2, main_branch = ?3, verify_cmd = ?4 WHERE id = ?1",
                    params![project.id, project.name, project.main_branch, project.verify_cmd],
                )
                .map_err(db)?;
            let data = Value::Object(changes);
            record(tx, actor, None, "project.updated", Some(project.id), None, data, now)?;
            Ok(project)
        })
    }

    pub fn projects(&self) -> Result<Vec<Project>, Error> {
        self.read(|conn| {
            let mut statement = conn
                .prepare(&format!("SELECT {COLUMNS} FROM projects ORDER BY slug"))
                .map_err(db)?;
            let rows = statement.query_map([], from_row).map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)
        })
    }

    pub fn project(&self, slug: &str) -> Result<Project, Error> {
        self.read(|conn| load(conn, slug))
    }
}
