//! Run routes.

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::{IntoParams, ToSchema};
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, Comment, Run, RunId};
use wzdr_core::rules;

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiPath, ApiQuery, OkResponse, ReplyError, parse_bool_flag};
use crate::state::ServerState;

const DEFAULT_LOG_TAIL: usize = 200;

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct RunsQuery {
    active: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct RunLogQuery {
    tail: Option<usize>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct MessageRunBody {
    pub text: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct MessageRunResponse {
    pub comment: Comment,
    pub delivered: bool,
}

/// List runs, newest first, optionally filtered to active ones.
#[utoipa::path(
    get,
    path = "/api/runs",
    params(RunsQuery),
    responses(
        (status = 200, description = "Runs", body = Vec<Run>),
        (status = 400, description = "Invalid query", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<ServerState>,
    ApiQuery(query): ApiQuery<RunsQuery>,
) -> Result<Json<Vec<Run>>, ReplyError> {
    let active = parse_bool_flag(query.active.as_deref(), "active")?;
    let runs = state.store(move |s| s.runs(None, active)).await?;
    Ok(Json(runs))
}

/// Get one run by id.
#[utoipa::path(
    get,
    path = "/api/runs/{id}",
    params(("id" = i64, Path, description = "Run id")),
    responses(
        (status = 200, description = "Run", body = Run),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<ServerState>,
    ApiPath(id): ApiPath<RunId>,
) -> Result<Json<Run>, ReplyError> {
    let run = state.store(move |s| s.run(id)).await?;
    Ok(Json(run))
}

/// Tail the harness stream lines of a run (user or lead).
#[utoipa::path(
    get,
    path = "/api/runs/{id}/log",
    params(("id" = i64, Path, description = "Run id"), RunLogQuery),
    responses(
        (status = 200, description = "Log lines", body = Vec<String>),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn log(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<RunId>,
    ApiQuery(query): ApiQuery<RunLogQuery>,
) -> Result<Json<Vec<String>>, ReplyError> {
    if !matches!(actor, Actor::Human | Actor::Lead) {
        return Err(
            Error::Forbidden("only the user or the lead may read a run's log".into()).into()
        );
    }
    let _run = state.store(move |s| s.run(id)).await?;
    let tail = query.tail.unwrap_or(DEFAULT_LOG_TAIL);
    let lines = state.engine(move |e| e.run_log(id, tail)).await?;
    Ok(Json(lines))
}

/// Stop an active run (user or lead).
#[utoipa::path(
    post,
    path = "/api/runs/{id}/stop",
    params(("id" = i64, Path, description = "Run id")),
    responses(
        (status = 200, description = "Stop requested", body = OkResponse),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn stop(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<RunId>,
) -> Result<Json<OkResponse>, ReplyError> {
    rules::check_run_control(&actor).map_err(ReplyError::from)?;
    let _run = state.store(move |s| s.run(id)).await?;
    state.engine(move |e| e.stop_run(id)).await?;
    Ok(Json(OkResponse { ok: true }))
}

/// Post a comment on the run's card, deliver the message to the run, and record `run.message`.
#[utoipa::path(
    post,
    path = "/api/runs/{id}/messages",
    params(("id" = i64, Path, description = "Run id")),
    request_body = MessageRunBody,
    responses(
        (status = 200, description = "Message recorded and sent", body = MessageRunResponse),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn message(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<RunId>,
    ApiJson(body): ApiJson<MessageRunBody>,
) -> Result<Json<MessageRunResponse>, ReplyError> {
    rules::check_run_control(&actor).map_err(ReplyError::from)?;
    let run = state.store(move |s| s.run(id)).await?;
    if run.ended_at.is_some() {
        return Err(Error::Conflict(format!(
            "run {id} has already ended: send a message to a live run only"
        ))
        .into());
    }
    let timestamp = now();
    let text = body.text;
    let text_for_comment = text.clone();
    let card_id = run.card_id;
    let comment =
        state.store(move |s| s.comment(&actor, card_id, &text_for_comment, timestamp)).await?;
    let delivered = state.engine(move |e| e.message_run(id, &text)).await?;
    let note_timestamp = now();
    let comment_id = comment.id;
    state
        .store(move |s| {
            s.note_run(
                id,
                "run.message",
                json!({"comment_id": comment_id, "delivered": delivered}),
                note_timestamp,
            )
        })
        .await?;
    Ok(Json(MessageRunResponse { comment, delivered }))
}
