//! Projects: a git repository the board's cards are about.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Map, Value, json};
use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, MergeMode, NewProject, Project, ProjectId, ProjectPatch, ProjectStatus, Timestamp,
};
use wzdr_core::rules;

use crate::record::record;
use crate::repos;
use crate::{Store, db};

const COLUMNS: &str = "id, slug, name, repo, main_branch, verify_cmd, created_at, archived_at, \
                       description, status, spec_version, merge_mode";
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
        description: row.get("description")?,
        status: {
            let text: String = row.get("status")?;
            ProjectStatus::parse(&text).ok_or_else(|| {
                rusqlite::Error::InvalidColumnType(9, "status".into(), rusqlite::types::Type::Text)
            })?
        },
        spec_version: row.get("spec_version")?,
        builds_on: Vec::new(),
        used_by: Vec::new(),
        merge_mode: {
            let text: String = row.get("merge_mode")?;
            MergeMode::parse(&text).ok_or_else(|| {
                let kind = rusqlite::types::Type::Text;
                rusqlite::Error::InvalidColumnType(11, "merge_mode".into(), kind)
            })?
        },
    })
}

/// The slugs on the other end of a project's links: `from_column` is the project's own side.
fn linked(
    conn: &Connection,
    id: ProjectId,
    from_column: &str,
    to_column: &str,
) -> Result<Vec<String>, Error> {
    let mut statement = conn
        .prepare(&format!(
            "SELECT p.slug FROM project_links l JOIN projects p ON p.id = l.{to_column}
             WHERE l.{from_column} = ?1 ORDER BY p.slug"
        ))
        .map_err(db)?;
    let rows = statement.query_map([id], |row| row.get::<_, String>(0)).map_err(db)?;
    rows.collect::<Result<_, _>>().map_err(db)
}

fn with_links(conn: &Connection, mut project: Project) -> Result<Project, Error> {
    project.builds_on = linked(conn, project.id, "from_id", "to_id")?;
    project.used_by = linked(conn, project.id, "to_id", "from_id")?;
    Ok(project)
}

pub(crate) fn load_by_id(conn: &Connection, id: ProjectId) -> Result<Project, Error> {
    let project = conn
        .query_row(&format!("SELECT {COLUMNS} FROM projects WHERE id = ?1"), [id], from_row)
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("there is no project {id}")))?;
    with_links(conn, project)
}

pub(crate) fn load(conn: &Connection, slug: &str) -> Result<Project, Error> {
    let project = conn
        .query_row(&format!("SELECT {COLUMNS} FROM projects WHERE slug = ?1"), [slug], from_row)
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("there is no project `{slug}`: create it first")))?;
    with_links(conn, project)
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
            if let Some((slug, archived)) = repos::holder(&tx.db, &new.repo)? {
                let mut sentence = format!(
                    "`{}` is already the repository of project `{slug}`: a repository is one project's",
                    new.repo
                );
                if archived {
                    sentence.push_str(&format!("; bring it back with `wzdr project unarchive {slug}`"));
                }
                return Err(Error::Conflict(sentence));
            }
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
                        "a project already has the slug `{}`: use another one",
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
            let mut project = load(&tx.db, slug)?;
            rules::check_project_patch(actor, &project, patch)?;
            let waiting: u32 = tx
                .db
                .query_row(
                    "SELECT COUNT(*) FROM cards WHERE project_id = ?1 AND status = 'done'
                     AND merged_sha IS NULL AND pull_request IS NOT NULL AND archived_at IS NULL",
                    [project.id],
                    |row| row.get(0),
                )
                .map_err(db)?;
            rules::check_merge_switch(&project, patch, waiting)?;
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
            if let Some(description) = &patch.description
                && *description != project.description
            {
                change("description", json!(project.description), json!(description));
                project.description.clone_from(description);
            }
            if let Some(status) = patch.status
                && status != project.status
            {
                change("status", json!(project.status), json!(status));
                project.status = status;
            }
            if let Some(mode) = patch.merge_mode
                && mode != project.merge_mode
            {
                change("merge_mode", json!(project.merge_mode), json!(mode));
                project.merge_mode = mode;
            }
            if changes.is_empty() {
                return Ok(project);
            }
            tx.db
                .execute(
                    "UPDATE projects SET name = ?2, main_branch = ?3, verify_cmd = ?4,
                     description = ?5, status = ?6, merge_mode = ?7 WHERE id = ?1",
                    params![
                        project.id,
                        project.name,
                        project.main_branch,
                        project.verify_cmd,
                        project.description,
                        project.status.as_str(),
                        project.merge_mode.as_str()
                    ],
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
                .prepare(&format!("SELECT {COLUMNS} FROM projects ORDER BY name, slug"))
                .map_err(db)?;
            let rows = statement.query_map([], from_row).map_err(db)?;
            let projects = rows.collect::<Result<Vec<_>, _>>().map_err(db)?;
            projects.into_iter().map(|project| with_links(conn, project)).collect()
        })
    }

    pub fn project(&self, slug: &str) -> Result<Project, Error> {
        self.read(|conn| load(conn, slug))
    }

    /// Set a project apart: the user alone, and only when none of its cards is open.
    pub fn archive_project(
        &self,
        actor: &Actor,
        slug: &str,
        now: Timestamp,
    ) -> Result<Project, Error> {
        self.mutate(|tx| {
            let project = load(&tx.db, slug)?;
            let open: u32 = tx
                .db
                .query_row(
                    "SELECT COUNT(*) FROM cards WHERE project_id = ?1 AND archived_at IS NULL
                     AND NOT (status = 'done' AND merged_sha IS NOT NULL)",
                    [project.id],
                    |row| row.get(0),
                )
                .map_err(db)?;
            rules::check_project_archive(actor, &project, open)?;
            tx.db
                .execute(
                    "UPDATE projects SET archived_at = ?2 WHERE id = ?1",
                    params![project.id, now],
                )
                .map_err(db)?;
            record(
                tx,
                actor,
                None,
                "project.archived",
                Some(project.id),
                None,
                json!({"slug": slug}),
                now,
            )?;
            load(&tx.db, slug)
        })
    }

    /// Bring an archived project back as it was.
    pub fn unarchive_project(
        &self,
        actor: &Actor,
        slug: &str,
        now: Timestamp,
    ) -> Result<Project, Error> {
        self.mutate(|tx| {
            let project = load(&tx.db, slug)?;
            rules::check_project_unarchive(actor, &project)?;
            tx.db
                .execute("UPDATE projects SET archived_at = NULL WHERE id = ?1", [project.id])
                .map_err(db)?;
            record(
                tx,
                actor,
                None,
                "project.unarchived",
                Some(project.id),
                None,
                json!({"slug": slug}),
                now,
            )?;
            load(&tx.db, slug)
        })
    }

    /// `slug` builds on `to`.
    pub fn link_project(
        &self,
        actor: &Actor,
        slug: &str,
        to: &str,
        now: Timestamp,
    ) -> Result<Project, Error> {
        self.mutate(|tx| {
            let from = load(&tx.db, slug)?;
            let target = load(&tx.db, to)?;
            let edges = edges(&tx.db)?;
            rules::check_link(actor, &from, &target, &edges)?;
            tx.db
                .execute(
                    "INSERT INTO project_links (from_id, to_id, created_by, created_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![from.id, target.id, actor.label(), now],
                )
                .map_err(db)?;
            let data = json!({"slug": slug, "to": to});
            record(tx, actor, None, "project.linked", Some(from.id), None, data, now)?;
            load(&tx.db, slug)
        })
    }

    /// `slug` no longer builds on `to`.
    pub fn unlink_project(
        &self,
        actor: &Actor,
        slug: &str,
        to: &str,
        now: Timestamp,
    ) -> Result<Project, Error> {
        self.mutate(|tx| {
            let from = load(&tx.db, slug)?;
            let target = load(&tx.db, to)?;
            rules::check_unlink(actor, &from)?;
            let removed = tx
                .db
                .execute(
                    "DELETE FROM project_links WHERE from_id = ?1 AND to_id = ?2",
                    params![from.id, target.id],
                )
                .map_err(db)?;
            if removed == 0 {
                return Err(Error::NotFound(format!("project `{slug}` does not build on `{to}`")));
            }
            let data = json!({"slug": slug, "to": to});
            record(tx, actor, None, "project.unlinked", Some(from.id), None, data, now)?;
            load(&tx.db, slug)
        })
    }
}

fn edges(conn: &Connection) -> Result<Vec<(ProjectId, ProjectId)>, Error> {
    let mut statement = conn.prepare("SELECT from_id, to_id FROM project_links").map_err(db)?;
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, ProjectId>(0)?, row.get::<_, ProjectId>(1)?)))
        .map_err(db)?;
    rows.collect::<Result<_, _>>().map_err(db)
}
