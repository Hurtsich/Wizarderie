//! The roles of the agents.

use rusqlite::{Connection, Row, params};
use serde_json::{Map, Value, json};
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, Role, Timestamp};
use wzdr_core::ports::HarnessInfo;
use wzdr_core::rules;

use crate::record::record;
use crate::{Store, column_json, column_required, db, json as to_json, word};

const COLUMNS: &str = "name, duty, harness, model, effort, prompt, skills, max_instances, network,
                       sandbox, builtin, active";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Role> {
    Ok(Role {
        name: row.get("name")?,
        duty: column_required(row, "duty")?,
        harness: row.get("harness")?,
        model: row.get("model")?,
        effort: row.get("effort")?,
        prompt: row.get("prompt")?,
        skills: column_json(row, "skills")?.unwrap_or_default(),
        max_instances: row.get("max_instances")?,
        network: column_required(row, "network")?,
        sandbox: column_required(row, "sandbox")?,
        builtin: row.get("builtin")?,
        active: row.get("active")?,
    })
}

/// By name, the inactive ones included.
pub(crate) fn all(conn: &Connection) -> Result<Vec<Role>, Error> {
    let mut statement =
        conn.prepare(&format!("SELECT {COLUMNS} FROM roles ORDER BY name")).map_err(db)?;
    let rows = statement.query_map([], from_row).map_err(db)?;
    rows.collect::<Result<_, _>>().map_err(db)
}

fn write(conn: &Connection, role: &Role, now: Timestamp) -> Result<(), Error> {
    conn.execute(
        "INSERT OR REPLACE INTO roles (name, duty, harness, model, effort, prompt, skills,
           max_instances, network, sandbox, builtin, active, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            role.name,
            word(&role.duty)?,
            role.harness,
            role.model,
            role.effort,
            role.prompt,
            to_json(&role.skills)?,
            role.max_instances,
            word(&role.network)?,
            word(&role.sandbox)?,
            role.builtin,
            role.active,
            now
        ],
    )
    .map_err(db)?;
    Ok(())
}

/// `{field: {from, to}}` for each field that differs; every field of a new role, from null.
fn changes(before: Option<&Role>, after: &Role) -> Result<Map<String, Value>, Error> {
    let fields = |role: &Role| match serde_json::to_value(role) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(Error::Internal("a role that is not an object".into())),
    };
    let old = before.map(fields).transpose()?.unwrap_or_default();
    Ok(fields(after)?
        .into_iter()
        .filter(|(name, value)| name != "name" && old.get(name) != Some(value))
        .map(|(name, value)| {
            let from = old.get(&name).cloned().unwrap_or(Value::Null);
            (name, json!({"from": from, "to": value}))
        })
        .collect())
}

impl Store {
    pub fn roles(&self) -> Result<Vec<Role>, Error> {
        self.read(all)
    }

    /// Creates the role or replaces it. `builtin` is the board's to say, not the caller's.
    pub fn save_role(
        &self,
        actor: &Actor,
        role: &Role,
        harnesses: &[HarnessInfo],
        now: Timestamp,
    ) -> Result<Role, Error> {
        self.mutate(|tx| {
            rules::check_admin(actor)?;
            rules::check_role(role, harnesses)?;
            let before = all(&tx.db)?.into_iter().find(|r| r.name == role.name);
            let saved =
                Role { builtin: before.as_ref().is_some_and(|r| r.builtin), ..role.clone() };
            if before.as_ref() == Some(&saved) {
                return Ok(saved);
            }
            let data = json!({
                "name": saved.name,
                "changes": changes(before.as_ref(), &saved)?,
                "created": before.is_none(),
            });
            write(&tx.db, &saved, now)?;
            record(tx, actor, None, "role.saved", None, None, data, now)?;
            Ok(saved)
        })
    }

    /// Gives a role its first prompt: one it already has is left as it is.
    pub fn seed_role_prompt(&self, name: &str, prompt: &str, now: Timestamp) -> Result<(), Error> {
        self.mutate(|tx| {
            let Some(before) = all(&tx.db)?.into_iter().find(|r| r.name == name) else {
                return Err(Error::NotFound(format!("there is no role `{name}`")));
            };
            if !before.prompt.is_empty() || prompt.is_empty() {
                return Ok(());
            }
            let after = Role { prompt: prompt.to_owned(), ..before.clone() };
            let data = json!({
                "name": name,
                "changes": changes(Some(&before), &after)?,
                "created": false,
            });
            write(&tx.db, &after, now)?;
            record(tx, &Actor::System, None, "role.saved", None, None, data, now)
        })
    }
}
