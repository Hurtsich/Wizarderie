//! Liveness and caller identity routes.

use axum::Json;
use serde::Serialize;
use utoipa::ToSchema;
use wzdr_core::model::{Actor, Timestamp};

use crate::auth::CurrentActor;
use crate::reply::ReplyError;
use crate::state::ServerState;

#[derive(Debug, Serialize, ToSchema)]
pub struct HealthResponse {
    pub version: String,
    pub schema: u32,
    #[schema(value_type = i64)]
    pub started_at: Timestamp,
}

/// Server health, version and schema version.
#[utoipa::path(
    get,
    path = "/api/health",
    responses(
        (status = 200, description = "Server health", body = HealthResponse),
    )
)]
pub(crate) async fn health(
    axum::extract::State(state): axum::extract::State<ServerState>,
) -> Result<Json<HealthResponse>, ReplyError> {
    let schema = state.store(|s| s.schema_version()).await?;
    Ok(Json(HealthResponse {
        version: state.app.version.to_owned(),
        schema,
        started_at: state.app.started_at,
    }))
}

/// Actor resolved from the caller's bearer token.
#[utoipa::path(
    get,
    path = "/api/whoami",
    responses(
        (status = 200, description = "Authenticated actor", body = Actor),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn whoami(CurrentActor(actor): CurrentActor) -> Json<Actor> {
    Json(actor)
}
