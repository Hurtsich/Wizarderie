//! Request routes.

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use wzdr_core::model::{Request, RequestAnswer, RequestId};
use wzdr_store::CardFilter;

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiPath, ApiQuery, ReplyError, parse_bool_flag};
use crate::state::ServerState;

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct RequestsQuery {
    open: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct AppliedBody {
    /// What was done with the answer.
    pub note: Option<String>,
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

/// One request, whatever its card.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct RequestShown {
    #[serde(flatten)]
    pub request: Request,
    /// An agent is the one that will apply this answer: the card it was asked on is worked by a
    /// role, whose next run is told the answer and told to say what it did with it. A page offers
    /// "mark as applied" only when it is not.
    pub agent_applies: bool,
}

/// One request, whatever its card.
#[utoipa::path(
    get,
    path = "/api/requests/{id}",
    params(("id" = i64, Path, description = "Request id")),
    responses(
        (status = 200, description = "The request, and whether an agent applies its answer", body = RequestShown),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<ServerState>,
    ApiPath(id): ApiPath<RequestId>,
) -> Result<Json<RequestShown>, ReplyError> {
    let (request, cards) = state
        .store(move |s| {
            let request = s.request(id)?;
            let cards = s.cards(&CardFilter::default())?;
            Ok((request, cards))
        })
        .await?;
    Ok(Json(RequestShown {
        agent_applies: wzdr_core::home::agent_applies(request.card_id, &cards),
        request,
    }))
}

/// Say what was done with an answer: the user, the lead, or an agent of the request's card.
#[utoipa::path(
    post,
    path = "/api/requests/{id}/applied",
    params(("id" = i64, Path, description = "Request id")),
    request_body = AppliedBody,
    responses(
        (status = 200, description = "The request, marked applied", body = Request),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn applied(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<RequestId>,
    ApiJson(body): ApiJson<AppliedBody>,
) -> Result<Json<Request>, ReplyError> {
    let timestamp = now();
    let request =
        state.store(move |s| s.mark_applied(&actor, id, body.note.as_deref(), timestamp)).await?;
    Ok(Json(request))
}

/// Answer an open request (user only).
#[utoipa::path(
    post,
    path = "/api/requests/{id}/answer",
    params(("id" = i64, Path, description = "Request id")),
    request_body = RequestAnswer,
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
    ApiJson(answer): ApiJson<RequestAnswer>,
) -> Result<Json<Request>, ReplyError> {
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
