//! Signing a browser page in: a one-time code, or a token typed by hand, becomes a session cookie.
//!
//! The page never receives the token: what it holds is an `HttpOnly` cookie (`super::auth::cookie_name`)
//! that no script reads, sent with every request of its origin. Leaving closes the session on the
//! server, so every tab that shares the cookie loses it together.

use std::time::Instant;

use axum::Json;
use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use wzdr_core::error::Error;
use wzdr_core::model::Actor;

use crate::auth::{CurrentActor, bearer_token, cookie_name, session_cookie};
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
pub struct SignInBody {
    /// A one-time code of `wzdr open` (case, spaces and dashes ignored).
    pub code: Option<String>,
    /// A token, typed by hand.
    pub token: Option<String>,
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

/// Signs a page in: a code of `wzdr open` (spent, it stands for the user's token) or a token typed
/// by hand; the answer is one session cookie, never a token in the body.
#[utoipa::path(
    post,
    path = "/api/session",
    request_body = SignInBody,
    responses(
        (status = 204, description = "Signed in: the session cookie is set, no token is sent back"),
        (status = 400, description = "Neither a code nor a token, or both", body = crate::reply::ErrorBody),
        (status = 401, description = "Unknown, used or expired code; unknown or revoked token", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn exchange(
    State(state): State<ServerState>,
    ApiJson(body): ApiJson<SignInBody>,
) -> Result<Response, ReplyError> {
    let token = match (body.code, body.token) {
        (Some(code), None) => state
            .codes
            .take(&code, Instant::now())
            .ok_or_else(|| ReplyError::unauthorized("unknown, used or expired code"))?,
        (None, Some(typed)) => {
            let candidate = typed.trim().to_owned();
            let asked = candidate.clone();
            let found = state.store(move |s| s.actor_for(&asked)).await?;
            if found.is_none() {
                return Err(ReplyError::unauthorized("invalid or revoked token"));
            }
            candidate
        }
        _ => return Err(Error::Invalid("give a code or a token".into()).into()),
    };
    let secret = state.sessions.start(token, Instant::now()).map_err(ReplyError::from)?;
    Ok(with_cookie(StatusCode::NO_CONTENT, signed_in(state.app.port, &secret)))
}

/// Leaves: the session the cookie stands for is closed here and every stream it holds stops — so
/// every tab that shares the cookie is signed out with this one.
#[utoipa::path(
    delete,
    path = "/api/session",
    responses((status = 204, description = "Signed out: the cookie is cleared and its session closed"))
)]
pub(crate) async fn sign_out(State(state): State<ServerState>, headers: HeaderMap) -> Response {
    let name = cookie_name(state.app.port);
    if let Some(secret) = session_cookie(&headers, &name) {
        state.sessions.end(&secret);
    }
    with_cookie(StatusCode::NO_CONTENT, signed_out(state.app.port))
}

/// The cookie that holds a session: `HttpOnly` (no script reads it), `SameSite=Strict` (no other
/// site sends it), host-only (no `Domain`), for the whole page. No `Max-Age`: the browser forgets
/// it when closed, and the server when it restarts.
fn signed_in(port: u16, secret: &str) -> String {
    format!("{}={secret}; HttpOnly; SameSite=Strict; Path=/", cookie_name(port))
}

/// The cookie that clears one.
fn signed_out(port: u16) -> String {
    format!("{}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0", cookie_name(port))
}

fn with_cookie(status: StatusCode, cookie: String) -> Response {
    let mut response = status.into_response();
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        headers.insert(SET_COOKIE, value);
    }
    response
}
