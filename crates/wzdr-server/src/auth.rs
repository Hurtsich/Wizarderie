//! Bearer token authentication and Origin / Host guard (plan §13.1).

use axum::extract::{FromRequestParts, Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    ACCESS_CONTROL_MAX_AGE, AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN, VARY,
};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use wzdr_core::error::Error;
use wzdr_core::model::Actor;

use crate::reply::ReplyError;
use crate::state::ServerState;

const ALLOW_DEV_ORIGIN: bool = cfg!(debug_assertions);
const ALLOWED_METHODS: &str = "GET, POST, PUT, PATCH, DELETE, OPTIONS";
const ALLOWED_HEADERS: &str = "Authorization, Content-Type, Accept, Last-Event-ID";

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
    let origin = match check_host_and_origin(req.headers(), state.app.port, ALLOW_DEV_ORIGIN) {
        Ok(origin) => origin,
        Err(err) => return err.into_response(),
    };

    if req.method() == Method::OPTIONS {
        let mut response = StatusCode::NO_CONTENT.into_response();
        if let Some(origin_val) = origin {
            let headers = response.headers_mut();
            headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin_val);
            headers.insert(ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static(ALLOWED_METHODS));
            headers.insert(ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static(ALLOWED_HEADERS));
            headers.insert(ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
            headers.insert(VARY, HeaderValue::from_static("Origin"));
        }
        return response;
    }

    let path = req.uri().path();
    let is_api = path == "/api" || path.starts_with("/api/");
    let is_health = req.method() == Method::GET && path == "/api/health";

    // The exchange of a one-time code for a token: the code is its proof (`routes::session`).
    let is_exchange = req.method() == Method::POST && path == "/api/session";

    if is_api && !is_health && !is_exchange {
        let Some(token) = bearer_token(req.headers()) else {
            return attach_cors_origin(
                ReplyError::unauthorized("missing bearer token").into_response(),
                origin,
            );
        };
        match state.store(move |s| s.actor_for(&token)).await {
            Ok(Some(actor)) => {
                req.extensions_mut().insert(actor);
            }
            Ok(None) => {
                return attach_cors_origin(
                    ReplyError::unauthorized("invalid or revoked token").into_response(),
                    origin,
                );
            }
            Err(err) => return attach_cors_origin(err.into_response(), origin),
        }
    }

    let mut response = next.run(req).await;
    if is_api
        && response.status() == StatusCode::METHOD_NOT_ALLOWED
        && !response.headers().contains_key(CONTENT_TYPE)
    {
        response = ReplyError::method_not_allowed("method not allowed").into_response();
    }
    attach_cors_origin(response, origin)
}

fn attach_cors_origin(mut response: Response, origin: Option<HeaderValue>) -> Response {
    if let Some(origin_val) = origin {
        let headers = response.headers_mut();
        headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin_val);
        headers.insert(VARY, HeaderValue::from_static("Origin"));
    }
    response
}

pub(crate) fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = raw.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    (!token.is_empty()).then(|| token.to_owned())
}

fn check_host_and_origin(
    headers: &HeaderMap,
    port: u16,
    allow_dev_origin: bool,
) -> Result<Option<HeaderValue>, ReplyError> {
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
        if !allowed_origin(origin, port, allow_dev_origin) {
            return Err(Error::Forbidden(format!("Origin `{origin}` is not allowed")).into());
        }
        return Ok(Some(origin_hdr.clone()));
    }

    Ok(None)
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

fn allowed_origin(raw: &str, port: u16, allow_dev_origin: bool) -> bool {
    let origin = raw.trim().to_ascii_lowercase();
    if origin == "tauri://localhost" || origin == "http://tauri.localhost" {
        return true;
    }
    if allow_dev_origin && origin == "http://localhost:5173" {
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

#[cfg(test)]
mod tests {
    use super::allowed_origin;

    #[test]
    fn dev_origin_only_allowed_when_enabled() {
        assert!(allowed_origin("http://localhost:5173", 7717, true));
        assert!(!allowed_origin("http://localhost:5173", 7717, false));
        assert!(!allowed_origin("*", 7717, true));
        assert!(allowed_origin("tauri://localhost", 7717, false));
        assert!(allowed_origin("http://tauri.localhost", 7717, false));
    }
}
