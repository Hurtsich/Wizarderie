//! Bearer token authentication and Origin / Host guard (plan §13.1).

use axum::extract::{FromRequestParts, Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use wzdr_core::error::Error;
use wzdr_core::model::Actor;

use crate::reply::ReplyError;
use crate::state::ServerState;

/// Authenticated actor extracted from request extensions.
#[derive(Debug, Clone)]
pub(crate) struct CurrentActor(pub Actor);

impl<S> FromRequestParts<S> for CurrentActor
where
    S: Send + Sync,
{
    type Rejection = ReplyError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Actor>()
            .cloned()
            .map(CurrentActor)
            .ok_or_else(|| ReplyError::unauthorized("missing authentication"))
    }
}

pub(crate) async fn require_auth_and_origin(
    State(state): State<ServerState>,
    mut req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path();
    let is_api = path == "/api" || path.starts_with("/api/");
    let is_health = req.method() == Method::GET && path == "/api/health";

    if is_api && !is_health {
        let Some(token) = bearer_token(req.headers()) else {
            return ReplyError::unauthorized("missing bearer token").into_response();
        };
        match state.store(move |s| s.actor_for(&token)).await {
            Ok(Some(actor)) => {
                req.extensions_mut().insert(actor);
            }
            Ok(None) => {
                return ReplyError::unauthorized("invalid or revoked token").into_response();
            }
            Err(err) => return err.into_response(),
        }
    }

    if let Err(err) = check_host_and_origin(req.headers(), state.app.port) {
        return err.into_response();
    }

    let response = next.run(req).await;
    if is_api
        && response.status() == StatusCode::METHOD_NOT_ALLOWED
        && !response.headers().contains_key(CONTENT_TYPE)
    {
        return ReplyError::method_not_allowed("method not allowed").into_response();
    }
    response
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = raw.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    (!token.is_empty()).then(|| token.to_owned())
}

fn check_host_and_origin(headers: &HeaderMap, port: u16) -> Result<(), ReplyError> {
    if let Some(host_hdr) = headers.get(HOST) {
        let host = host_hdr
            .to_str()
            .map_err(|_| ReplyError::from(Error::Forbidden("invalid Host header".into())))?;
        if !allowed_host(host, port) {
            return Err(Error::Forbidden(format!("Host `{host}` is not allowed")).into());
        }
    }

    if let Some(origin_hdr) = headers.get(ORIGIN) {
        let origin = origin_hdr
            .to_str()
            .map_err(|_| ReplyError::from(Error::Forbidden("invalid Origin header".into())))?;
        if !allowed_origin(origin, port) {
            return Err(Error::Forbidden(format!("Origin `{origin}` is not allowed")).into());
        }
    }

    Ok(())
}

fn allowed_host(raw: &str, port: u16) -> bool {
    let host = raw.trim().to_ascii_lowercase();
    if port == 0 {
        return host == "127.0.0.1"
            || host == "localhost"
            || host.strip_prefix("127.0.0.1:").is_some_and(is_port)
            || host.strip_prefix("localhost:").is_some_and(is_port);
    }
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

fn allowed_origin(raw: &str, port: u16) -> bool {
    let origin = raw.trim().to_ascii_lowercase();
    if origin == "tauri://localhost" || origin == "http://tauri.localhost" {
        return true;
    }
    if port == 0 {
        return origin == "http://127.0.0.1"
            || origin == "http://localhost"
            || origin.strip_prefix("http://127.0.0.1:").is_some_and(is_port)
            || origin.strip_prefix("http://localhost:").is_some_and(is_port);
    }
    origin == format!("http://127.0.0.1:{port}") || origin == format!("http://localhost:{port}")
}

fn is_port(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
