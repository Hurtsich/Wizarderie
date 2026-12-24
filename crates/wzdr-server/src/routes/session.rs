//! Signing a browser page in: a one-time code, or a token typed by hand, becomes a session.
//!
//! The page never receives the token. It is given the two halves of a session (`crate::sessions`): an
//! `HttpOnly` cookie, and a proof in the answer's body, which it keeps in the storage of its origin and
//! sends in a header. Leaving closes the session on the server, so every tab that shares it loses it
//! together.

use std::time::Instant;

use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use wzdr_core::error::Error;
use wzdr_core::model::Actor;

use crate::auth::{CurrentActor, bearer_token, cookie_name, page_session};
use crate::codes::TTL;
use crate::reply::{ApiJson, ReplyError};
use crate::sessions::Resolved;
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

#[derive(Debug, Serialize, ToSchema)]
pub struct SignedIn {
    /// The page's half of its session, sent back in the header `Wzdr-Proof` of every request: the
    /// cookie alone is refused.
    pub proof: String,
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
/// by hand; the answer is a session cookie and the proof that goes with it, never a token. The
/// session the browser had is closed: it has one at a time, and leaving it leaves nothing behind.
#[utoipa::path(
    post,
    path = "/api/session",
    request_body = SignInBody,
    responses(
        (status = 200, description = "Signed in: the session cookie is set, the body holds its proof", body = SignedIn),
        (status = 400, description = "Neither a code nor a token, or both", body = crate::reply::ErrorBody),
        (status = 401, description = "Unknown, used or expired code; unknown or revoked token", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn exchange(
    State(state): State<ServerState>,
    headers: HeaderMap,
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
    if let Some(replaced) = page_session(&state, &headers) {
        state.sessions.end(&replaced.key);
    }
    let halves = state.sessions.start(token, Instant::now()).map_err(ReplyError::from)?;
    let cookie = signed_in(state.app.port, &halves.cookie);
    Ok(with_cookie(Json(SignedIn { proof: halves.proof }).into_response(), cookie))
}

/// Leaves: the session of this request is closed here and every stream it holds stops — so every tab
/// that shares it is signed out with this one. A token in `Authorization` holds no session: nothing ends.
#[utoipa::path(
    delete,
    path = "/api/session",
    responses(
        (status = 204, description = "Signed out: the session is closed and its cookie cleared"),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn sign_out(
    State(state): State<ServerState>,
    page: Option<Extension<Resolved>>,
) -> Response {
    if let Some(Extension(session)) = page {
        state.sessions.end(&session.key);
    }
    with_cookie(StatusCode::NO_CONTENT.into_response(), signed_out(state.app.port))
}

/// The cookie of a session: `HttpOnly` (no script reads it), `SameSite=Strict` (no other site sends
/// it), host-only (no `Domain`), for the whole page. No `Max-Age`: the browser forgets
/// it when closed, and the server when it restarts.
fn signed_in(port: u16, secret: &str) -> String {
    format!("{}={secret}; HttpOnly; SameSite=Strict; Path=/", cookie_name(port))
}

/// The cookie that clears one.
fn signed_out(port: u16) -> String {
    format!("{}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0", cookie_name(port))
}

fn with_cookie(mut response: Response, cookie: String) -> Response {
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        headers.insert(SET_COOKIE, value);
    }
    response
}
