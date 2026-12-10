//! Project routes.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use wzdr_core::model::{NewProject, Project, ProjectPatch};

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiPath, ReplyError};
use crate::state::ServerState;

/// List all projects.
#[utoipa::path(
    get,
    path = "/api/projects",
    responses(
        (status = 200, description = "Projects", body = Vec<Project>),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<ServerState>,
) -> Result<Json<Vec<Project>>, ReplyError> {
    let projects = state.store(|s| s.projects()).await?;
    Ok(Json(projects))
}

/// Create a project (user only).
#[utoipa::path(
    post,
    path = "/api/projects",
    request_body = NewProject,
    responses(
        (status = 201, description = "Created project", body = Project),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiJson(body): ApiJson<NewProject>,
) -> Result<(StatusCode, Json<Project>), ReplyError> {
    let timestamp = now();
    let project = state.store(move |s| s.create_project(&actor, &body, timestamp)).await?;
    state.app.engine.poke();
    Ok((StatusCode::CREATED, Json(project)))
}

/// Get one project by slug.
#[utoipa::path(
    get,
    path = "/api/projects/{slug}",
    params(("slug" = String, Path, description = "Project slug")),
    responses(
        (status = 200, description = "Project", body = Project),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<ServerState>,
    ApiPath(slug): ApiPath<String>,
) -> Result<Json<Project>, ReplyError> {
    let project = state.store(move |s| s.project(&slug)).await?;
    Ok(Json(project))
}

/// Update a project (user only).
#[utoipa::path(
    patch,
    path = "/api/projects/{slug}",
    params(("slug" = String, Path, description = "Project slug")),
    request_body = ProjectPatch,
    responses(
        (status = 200, description = "Updated project", body = Project),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(slug): ApiPath<String>,
    ApiJson(patch): ApiJson<ProjectPatch>,
) -> Result<Json<Project>, ReplyError> {
    let timestamp = now();
    let project = state.store(move |s| s.update_project(&actor, &slug, &patch, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(project))
}
