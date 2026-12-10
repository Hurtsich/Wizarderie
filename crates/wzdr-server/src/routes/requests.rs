//! Request routes.

use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};
use wzdr_core::model::{Request, RequestAnswer, RequestId};

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiPath, ApiQuery, ReplyError, parse_bool_flag};
use crate::state::ServerState;

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct RequestsQuery {
    open: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct AnswerRequestBody {
    #[serde(default)]
    pub options: Vec<usize>,
    pub text: Option<String>,
}

/// List requests across cards, optionally filtered to open ones.
#[utoipa::path(
    get,
    path = "/api/requests",
    params(RequestsQuery),
    responses(
        (status = 200, description = "Requests", body = Vec<Request>),
        (status = 400, description = "Invalid query", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<ServerState>,
    ApiQuery(query): ApiQuery<RequestsQuery>,
) -> Result<Json<Vec<Request>>, ReplyError> {
    let open = parse_bool_flag(query.open.as_deref(), "open")?;
    let requests = state.store(move |s| s.requests(None, open)).await?;
    Ok(Json(requests))
}

/// Answer an open request (user only).
#[utoipa::path(
    post,
    path = "/api/requests/{id}/answer",
    params(("id" = i64, Path, description = "Request id")),
    request_body = AnswerRequestBody,
    responses(
        (status = 200, description = "Answered request", body = Request),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn answer(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<RequestId>,
    ApiJson(body): ApiJson<AnswerRequestBody>,
) -> Result<Json<Request>, ReplyError> {
    let answer = RequestAnswer { options: body.options, text: body.text };
    let timestamp = now();
    let request = state.store(move |s| s.answer(&actor, id, &answer, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(request))
}

/// Withdraw an open request.
#[utoipa::path(
    post,
    path = "/api/requests/{id}/withdraw",
    params(("id" = i64, Path, description = "Request id")),
    responses(
        (status = 200, description = "Withdrawn request", body = Request),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn withdraw(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<RequestId>,
) -> Result<Json<Request>, ReplyError> {
    let timestamp = now();
    let request = state.store(move |s| s.withdraw(&actor, id, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(request))
}
