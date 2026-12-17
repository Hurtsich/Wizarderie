//! Project routes.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use wzdr_core::error::Error;
use wzdr_core::model::{NewProject, NewSpec, Project, ProjectPatch, Spec, SpecVersion};
use wzdr_core::rules;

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

/// The path as the store keeps it: links followed, no `..`, no trailing separator. 400 when it names no
/// folder.
pub(crate) fn resolved(path: &str) -> Result<String, Error> {
    if !std::path::Path::new(path).is_absolute() {
        return Err(Error::Invalid(format!(
            "`{path}` is not an absolute path: give the repository's full path"
        )));
    }
    let real = std::fs::canonicalize(path).ok().filter(|real| real.is_dir()).ok_or_else(|| {
        Error::Invalid(format!("`{path}` names no folder: give an existing repository"))
    })?;
    real.to_str()
        .map(str::to_owned)
        .ok_or_else(|| Error::Invalid(format!("`{path}` is not a path the board can keep")))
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
    ApiJson(mut body): ApiJson<NewProject>,
) -> Result<(StatusCode, Json<Project>), ReplyError> {
    // The actor is judged before the disk is read: whoever is not the user learns nothing of it.
    rules::check_admin(&actor)?;
    body.repo = resolved(&body.repo)?;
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

/// Update a project (the user; the lead for its description and its status between `scoping` and `active`).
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

/// Archive a project (user only, and none of its cards open).
#[utoipa::path(
    post,
    path = "/api/projects/{slug}/archive",
    params(("slug" = String, Path, description = "Project slug")),
    responses(
        (status = 200, description = "Archived project", body = Project),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn archive(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(slug): ApiPath<String>,
) -> Result<Json<Project>, ReplyError> {
    let timestamp = now();
    let project = state.store(move |s| s.archive_project(&actor, &slug, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(project))
}

/// Bring an archived project back (user only).
#[utoipa::path(
    post,
    path = "/api/projects/{slug}/unarchive",
    params(("slug" = String, Path, description = "Project slug")),
    responses(
        (status = 200, description = "Project", body = Project),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn unarchive(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(slug): ApiPath<String>,
) -> Result<Json<Project>, ReplyError> {
    let timestamp = now();
    let project = state.store(move |s| s.unarchive_project(&actor, &slug, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(project))
}

/// Say that a project builds on another (the user, the lead).
#[utoipa::path(
    put,
    path = "/api/projects/{slug}/links/{to}",
    params(
        ("slug" = String, Path, description = "Project slug"),
        ("to" = String, Path, description = "Slug of the project it builds on"),
    ),
    responses(
        (status = 200, description = "Project", body = Project),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn link(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath((slug, to)): ApiPath<(String, String)>,
) -> Result<Json<Project>, ReplyError> {
    let timestamp = now();
    let project = state.store(move |s| s.link_project(&actor, &slug, &to, timestamp)).await?;
    Ok(Json(project))
}

/// Remove a link (the user, the lead).
#[utoipa::path(
    delete,
    path = "/api/projects/{slug}/links/{to}",
    params(
        ("slug" = String, Path, description = "Project slug"),
        ("to" = String, Path, description = "Slug of the project it no longer builds on"),
    ),
    responses(
        (status = 200, description = "Project", body = Project),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn unlink(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath((slug, to)): ApiPath<(String, String)>,
) -> Result<Json<Project>, ReplyError> {
    let timestamp = now();
    let project = state.store(move |s| s.unlink_project(&actor, &slug, &to, timestamp)).await?;
    Ok(Json(project))
}

/// The project's current specification: version 0, empty, when it has none (anyone with a token).
#[utoipa::path(
    get,
    path = "/api/projects/{slug}/spec",
    params(("slug" = String, Path, description = "Project slug")),
    responses(
        (status = 200, description = "The current specification", body = Spec),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn spec(
    State(state): State<ServerState>,
    ApiPath(slug): ApiPath<String>,
) -> Result<Json<Spec>, ReplyError> {
    Ok(Json(state.store(move |s| s.spec(&slug)).await?))
}

/// Save a version of the specification, from the version it was written from (the user, the lead).
#[utoipa::path(
    put,
    path = "/api/projects/{slug}/spec",
    params(("slug" = String, Path, description = "Project slug")),
    request_body = NewSpec,
    responses(
        (status = 200, description = "The saved version, or the current one when the text is unchanged", body = Spec),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "The base is not the current version, or the project is archived", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn save_spec(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(slug): ApiPath<String>,
    ApiJson(new): ApiJson<NewSpec>,
) -> Result<Json<Spec>, ReplyError> {
    let timestamp = now();
    Ok(Json(state.store(move |s| s.save_spec(&actor, &slug, &new, timestamp)).await?))
}

/// Every version, newest first: number, author, instant, note — never a text (anyone with a token).
#[utoipa::path(
    get,
    path = "/api/projects/{slug}/spec/versions",
    params(("slug" = String, Path, description = "Project slug")),
    responses(
        (status = 200, description = "The versions", body = Vec<SpecVersion>),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn spec_versions(
    State(state): State<ServerState>,
    ApiPath(slug): ApiPath<String>,
) -> Result<Json<Vec<SpecVersion>>, ReplyError> {
    Ok(Json(state.store(move |s| s.spec_versions(&slug)).await?))
}

/// One version of the specification, with its text (anyone with a token).
#[utoipa::path(
    get,
    path = "/api/projects/{slug}/spec/versions/{version}",
    params(
        ("slug" = String, Path, description = "Project slug"),
        ("version" = u32, Path, description = "Version number"),
    ),
    responses(
        (status = 200, description = "The version", body = Spec),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn spec_version(
    State(state): State<ServerState>,
    ApiPath((slug, version)): ApiPath<(String, u32)>,
) -> Result<Json<Spec>, ReplyError> {
    Ok(Json(state.store(move |s| s.spec_at(&slug, version)).await?))
}
