//! A project's repositories more (plan I3 §7.3): a name, a path, a branch and a check command, beside
//! the project's own. A card names one by `cards.repo_id`; none is the project's own.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Map, Value, json};
use wzdr_core::error::Error;
use wzdr_core::model::{
    Actor, NewRepository, Project, ProjectId, Repository, RepositoryPatch, Timestamp,
};
use wzdr_core::rules;

use crate::projects;
use crate::record::record;
use crate::{Store, db};

const COLUMNS: &str = "name, path, main_branch, verify_cmd";
const DEFAULT_BRANCH: &str = "main";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Repository> {
    Ok(Repository {
        name: row.get("name")?,
        path: row.get("path")?,
        main_branch: row.get("main_branch")?,
        verify_cmd: row.get("verify_cmd")?,
    })
}

/// The repositories more of a project, by name.
pub(crate) fn of(conn: &Connection, project: ProjectId) -> Result<Vec<Repository>, Error> {
    let mut statement = conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM project_repos WHERE project_id = ?1 ORDER BY name"
        ))
        .map_err(db)?;
    let rows = statement.query_map([project], from_row).map_err(db)?;
    rows.collect::<Result<_, _>>().map_err(db)
}

/// The id of the repository `name` of `project`: a 400 that lists the ones the project has.
pub(crate) fn id_of(conn: &Connection, project: &Project, name: &str) -> Result<i64, Error> {
    let found = conn
        .query_row(
            "SELECT id FROM project_repos WHERE project_id = ?1 AND name = ?2",
            params![project.id, name],
            |row| row.get(0),
        )
        .optional()
        .map_err(db)?;
    if let Some(id) = found {
        return Ok(id);
    }
    let held: Vec<String> = of(conn, project.id)?.into_iter().map(|r| r.name).collect();
    let names = if held.is_empty() { "none".to_owned() } else { held.join(", ") };
    Err(Error::Invalid(format!(
        "project `{}` has no repository `{name}`; it has: {names}",
        project.slug
    )))
}

/// The project that holds `path` as its repository — its own or one more — and whether it is archived.
pub(crate) fn holder(conn: &Connection, path: &str) -> Result<Option<(String, bool)>, Error> {
    conn.query_row(
        "SELECT slug, archived_at IS NOT NULL FROM projects WHERE repo = ?1
         UNION ALL
         SELECT p.slug, p.archived_at IS NOT NULL FROM project_repos r
           JOIN projects p ON p.id = r.project_id WHERE r.path = ?1",
        [path],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
    )
    .optional()
    .map_err(db)
}

fn load(conn: &Connection, project: &Project, name: &str) -> Result<Repository, Error> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM project_repos WHERE project_id = ?1 AND name = ?2"),
        params![project.id, name],
        from_row,
    )
    .optional()
    .map_err(db)?
    .ok_or_else(|| {
        Error::NotFound(format!("project `{}` has no repository more `{name}`", project.slug))
    })
}

impl Store {
    /// The repositories more of a project, by name.
    pub fn repos(&self, slug: &str) -> Result<Vec<Repository>, Error> {
        self.read(|conn| {
            let project = projects::load(conn, slug)?;
            of(conn, project.id)
        })
    }

    pub fn repo(&self, slug: &str, name: &str) -> Result<Repository, Error> {
        self.read(|conn| {
            let project = projects::load(conn, slug)?;
            load(conn, &project, name)
        })
    }

    /// Add a repository to a project: the user alone. The path is as the route resolved it.
    pub fn add_repo(
        &self,
        actor: &Actor,
        slug: &str,
        new: &NewRepository,
        now: Timestamp,
    ) -> Result<Repository, Error> {
        self.mutate(|tx| {
            let project = projects::load(&tx.db, slug)?;
            let name = match new.name.as_deref().filter(|n| !n.is_empty()) {
                Some(name) => name.to_owned(),
                None => rules::repo_name(&new.path),
            };
            let held = of(&tx.db, project.id)?;
            rules::check_repo_add(actor, &project, &name, &held)?;
            if let Some((holder, archived)) = holder(&tx.db, &new.path)? {
                let mut sentence = format!(
                    "`{}` is already a repository of project `{holder}`: a repository is one project's",
                    new.path
                );
                if archived {
                    sentence.push_str(&format!("; bring it back with `wzdr project unarchive {holder}`"));
                }
                return Err(Error::Conflict(sentence));
            }
            let branch = new.main_branch.as_deref().filter(|b| !b.is_empty());
            tx.db
                .execute(
                    "INSERT INTO project_repos (project_id, name, path, main_branch, verify_cmd, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        project.id,
                        name,
                        new.path,
                        branch.unwrap_or(DEFAULT_BRANCH),
                        new.verify_cmd.as_deref().filter(|c| !c.is_empty()),
                        now
                    ],
                )
                .map_err(db)?;
            let repository = load(&tx.db, &project, &name)?;
            let data = json!({"slug": project.slug, "name": name});
            record(tx, actor, None, "project.repo_added", Some(project.id), None, data, now)?;
            Ok(repository)
        })
    }

    /// Change a repository's branch or check command. Its name and its path never change.
    pub fn update_repo(
        &self,
        actor: &Actor,
        slug: &str,
        name: &str,
        patch: &RepositoryPatch,
        now: Timestamp,
    ) -> Result<Repository, Error> {
        self.mutate(|tx| {
            let project = projects::load(&tx.db, slug)?;
            rules::check_repo_change(actor, &project)?;
            let mut repository = load(&tx.db, &project, name)?;
            let mut changes = Map::new();
            changes.insert("slug".into(), json!(slug));
            changes.insert("name".into(), json!(name));
            let mut change = |field: &str, from: Value, to: Value| {
                changes.insert(field.to_owned(), json!({"from": from, "to": to}));
            };
            let mut moved = false;
            if let Some(branch) = patch.main_branch.as_ref().filter(|b| !b.is_empty())
                && *branch != repository.main_branch
            {
                change("main_branch", json!(repository.main_branch), json!(branch));
                repository.main_branch.clone_from(branch);
                moved = true;
            }
            if let Some(command) = &patch.verify_cmd {
                let command = Some(command.clone()).filter(|c| !c.is_empty());
                if command != repository.verify_cmd {
                    change("verify_cmd", json!(repository.verify_cmd), json!(command));
                    repository.verify_cmd = command;
                    moved = true;
                }
            }
            if !moved {
                return Ok(repository);
            }
            tx.db
                .execute(
                    "UPDATE project_repos SET main_branch = ?3, verify_cmd = ?4
                     WHERE project_id = ?1 AND name = ?2",
                    params![project.id, name, repository.main_branch, repository.verify_cmd],
                )
                .map_err(db)?;
            let data = Value::Object(changes);
            record(tx, actor, None, "project.repo_updated", Some(project.id), None, data, now)?;
            Ok(repository)
        })
    }

    /// Remove a repository: refused while a card, of any state, names it. Answers those left.
    pub fn remove_repo(
        &self,
        actor: &Actor,
        slug: &str,
        name: &str,
        now: Timestamp,
    ) -> Result<Vec<Repository>, Error> {
        self.mutate(|tx| {
            let project = projects::load(&tx.db, slug)?;
            rules::check_repo_change(actor, &project)?;
            let id = id_found(&tx.db, &project, name)?;
            let cards: u32 = tx
                .db
                .query_row("SELECT COUNT(*) FROM cards WHERE repo_id = ?1", [id], |row| row.get(0))
                .map_err(db)?;
            if cards > 0 {
                return Err(Error::Conflict(format!(
                    "repository `{name}` of project `{slug}` is the repository of {cards} card(s): \
                     they keep their history there"
                )));
            }
            tx.db.execute("DELETE FROM project_repos WHERE id = ?1", [id]).map_err(db)?;
            let data = json!({"slug": slug, "name": name});
            record(tx, actor, None, "project.repo_removed", Some(project.id), None, data, now)?;
            of(&tx.db, project.id)
        })
    }
}

fn id_found(conn: &Connection, project: &Project, name: &str) -> Result<i64, Error> {
    load(conn, project, name)?;
    conn.query_row(
        "SELECT id FROM project_repos WHERE project_id = ?1 AND name = ?2",
        params![project.id, name],
        |row| row.get(0),
    )
    .map_err(db)
}
