//! Dispatcher status and harness resume routes.

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use wzdr_core::error::Error;
use wzdr_core::ports::HarnessInfo;
use wzdr_core::rules;

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiPath, ApiQuery, OkResponse, ReplyError, parse_bool_flag};
use crate::routes::lead::collect_inbox;
use crate::state::ServerState;

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct SandboxStatus {
    pub backend: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct LeadStatus {
    pub present: bool,
    pub armed: bool,
    pub pending: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct DispatcherHarness {
    #[serde(flatten)]
    pub info: HarnessInfo,
    /// The board counts on it: it has run a card, or an active role names it. One that is not
    /// available is then a failure; any other was simply never set up.
    pub expected: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct DispatcherStatus {
    pub paused: bool,
    pub max_runs: u32,
    pub running: u32,
    pub harnesses: Vec<DispatcherHarness>,
    pub sandbox: SandboxStatus,
    pub lead: LeadStatus,
}

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct StatusQuery {
    /// Probe the harnesses again instead of answering what the last probe (under a minute old) said.
    fresh: Option<String>,
}

/// Dispatcher status: settings, harnesses, sandbox, and lead watch.
#[utoipa::path(
    get,
    path = "/api/dispatcher",
    params(StatusQuery),
    responses(
        (status = 400, description = "Invalid query", body = crate::reply::ErrorBody),
        (status = 200, description = "Dispatcher status", body = DispatcherStatus),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn status(
    State(state): State<ServerState>,
    ApiQuery(query): ApiQuery<StatusQuery>,
) -> Result<Json<DispatcherStatus>, ReplyError> {
    let fresh = parse_bool_flag(query.fresh.as_deref(), "fresh")?;
    let watch = std::sync::Arc::clone(&state.app.watch);
    let engine = std::sync::Arc::clone(&state.app.engine);
    let current = now();
    if fresh {
        engine.reprobe();
    }
    let reply = state
        .store(move |s| {
            let settings = s.settings()?;
            let eng = engine.status();
            let mut expected = s.harnesses_ever_run()?;
            expected.extend(s.roles()?.into_iter().filter(|r| r.active).map(|r| r.harness));
            let harnesses = eng
                .harnesses
                .into_iter()
                .map(|info| DispatcherHarness { expected: expected.contains(&info.id), info })
                .collect();
            let pending = collect_inbox(s, engine.as_ref())?.notices.len();
            Ok(DispatcherStatus {
                paused: settings.paused,
                max_runs: settings.max_runs,
                running: eng.running,
                harnesses,
                sandbox: SandboxStatus {
                    backend: eng.sandbox_backend,
                    ok: eng.sandbox.ok,
                    detail: eng.sandbox.detail,
                },
                lead: LeadStatus { present: watch.present(current), armed: watch.armed(), pending },
            })
        })
        .await?;
    Ok(Json(reply))
}

/// Lift a harness suspension by hand (user only).
#[utoipa::path(
    post,
    path = "/api/harnesses/{id}/resume",
    params(("id" = String, Path, description = "Harness id")),
    responses(
        (status = 200, description = "Harness resumed", body = OkResponse),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn resume_harness(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<OkResponse>, ReplyError> {
    rules::check_admin(&actor).map_err(ReplyError::from)?;
    let harnesses = state.engine(|e| Ok(e.status().harnesses)).await?;
    if !harnesses.iter().any(|h| h.id == id) {
        return Err(Error::NotFound(format!("there is no harness `{id}`")).into());
    }
    let timestamp = now();
    state.store(move |s| s.note_harness_resumed(&actor, &id, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(OkResponse { ok: true }))
}
