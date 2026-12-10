//! Role routes.

use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use utoipa::ToSchema;
use wzdr_core::error::Error;
use wzdr_core::model::{Duty, Network, Role, SandboxMode};

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiPath, ReplyError};
use crate::state::ServerState;

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct SaveRoleBody {
    pub name: Option<String>,
    pub duty: Duty,
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub skills: Vec<String>,
    pub max_instances: u32,
    pub network: Network,
    pub sandbox: SandboxMode,
    #[serde(default)]
    pub builtin: bool,
    pub active: bool,
}

/// List all roles.
#[utoipa::path(
    get,
    path = "/api/roles",
    responses(
        (status = 200, description = "Roles", body = Vec<Role>),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list(State(state): State<ServerState>) -> Result<Json<Vec<Role>>, ReplyError> {
    let roles = state.store(|s| s.roles()).await?;
    Ok(Json(roles))
}

/// Create or replace a role (user only).
#[utoipa::path(
    put,
    path = "/api/roles/{name}",
    params(("name" = String, Path, description = "Role name")),
    request_body = SaveRoleBody,
    responses(
        (status = 200, description = "Saved role", body = Role),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn save(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(name): ApiPath<String>,
    ApiJson(body): ApiJson<SaveRoleBody>,
) -> Result<Json<Role>, ReplyError> {
    if let Some(given) = &body.name
        && given != &name
    {
        return Err(Error::Invalid(format!(
            "role name `{given}` in body does not match path `{name}`"
        ))
        .into());
    }
    let role = Role {
        name,
        duty: body.duty,
        harness: body.harness,
        model: body.model,
        effort: body.effort,
        prompt: body.prompt,
        skills: body.skills,
        max_instances: body.max_instances,
        network: body.network,
        sandbox: body.sandbox,
        builtin: body.builtin,
        active: body.active,
    };
    let harnesses = state.engine(|e| Ok(e.status().harnesses)).await?;
    let timestamp = now();
    let saved = state.store(move |s| s.save_role(&actor, &role, &harnesses, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(saved))
}
