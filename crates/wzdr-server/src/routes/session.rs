//! Signing a browser page in without its token in an address: a code, then the token.

use std::time::Instant;

use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::header::CACHE_CONTROL;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use wzdr_core::error::Error;
use wzdr_core::model::Actor;

use crate::auth::{CurrentActor, bearer_token};
use crate::codes::TTL;
use crate::reply::{ApiJson, ReplyError};
use crate::state::ServerState;

#[derive(Debug, Serialize, ToSchema)]
pub struct SessionCode {
    /// Ten letters and digits, to be exchanged once.
    pub code: String,
    pub expires_in_secs: u64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ExchangeBody {
    pub code: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SessionToken {
    pub token: String,
}

type NoStore<T> = ([(axum::http::HeaderName, &'static str); 1], Json<T>);

fn no_store<T>(body: T) -> NoStore<T> {
    ([(CACHE_CONTROL, "no-store")], Json(body))
}

/// A one-time code that stands for the token of this request (the user).
#[utoipa::path(
    post,
    path = "/api/session/codes",
    responses(
        (status = 200, description = "A code", body = SessionCode),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn code(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    headers: HeaderMap,
) -> Result<NoStore<SessionCode>, ReplyError> {
    if !matches!(actor, Actor::Human) {
        return Err(Error::Forbidden("only the user signs a page in".into()).into());
    }
    let token =
        bearer_token(&headers).ok_or_else(|| ReplyError::unauthorized("missing bearer token"))?;
    let code = wzdr_store::one_time_code()?;
    state.codes.add(code.clone(), token, Instant::now());
    Ok(no_store(SessionCode { code, expires_in_secs: TTL.as_secs() }))
}

/// The token a code stands for. No token is needed to ask: the code is the proof, and it is spent.
#[utoipa::path(
    post,
    path = "/api/session",
    request_body = ExchangeBody,
    responses(
        (status = 200, description = "The token", body = SessionToken),
        (status = 401, description = "Unknown, used or expired code", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn exchange(
    State(state): State<ServerState>,
    ApiJson(body): ApiJson<ExchangeBody>,
) -> Result<NoStore<SessionToken>, ReplyError> {
    let token = state
        .codes
        .take(&body.code, Instant::now())
        .ok_or_else(|| ReplyError::unauthorized("unknown, used or expired code"))?;
    Ok(no_store(SessionToken { token }))
}
