//! Settings routes.

use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use utoipa::ToSchema;
use wzdr_core::model::Settings;

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiPath, ReplyError};
use crate::state::ServerState;

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct SetSettingBody {
    pub value: String,
}

/// Read current settings.
#[utoipa::path(
    get,
    path = "/api/settings",
    responses(
        (status = 200, description = "Settings", body = Settings),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn get(State(state): State<ServerState>) -> Result<Json<Settings>, ReplyError> {
    let settings = state.store(|s| s.settings()).await?;
    Ok(Json(settings))
}

/// Change a single setting (user only).
#[utoipa::path(
    put,
    path = "/api/settings/{key}",
    params(("key" = String, Path, description = "Setting key")),
    request_body = SetSettingBody,
    responses(
        (status = 200, description = "Updated settings", body = Settings),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn set(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(key): ApiPath<String>,
    ApiJson(body): ApiJson<SetSettingBody>,
) -> Result<Json<Settings>, ReplyError> {
    let timestamp = now();
    let settings =
        state.store(move |s| s.set_setting(&actor, &key, &body.value, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(settings))
}
