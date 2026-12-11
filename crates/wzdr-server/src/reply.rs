//! JSON error replies and extractors that speak the error shape of §7.6.

use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::StatusCode;
use axum::http::header::{ACCEPT_LANGUAGE, CONTENT_LENGTH, CONTENT_TYPE};
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use utoipa::ToSchema;
use wzdr_core::error::Error;
use wzdr_core::refusals;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ErrorDetail {
    pub status: u16,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OkResponse {
    pub ok: bool,
}

/// An HTTP error response in the JSON shape of plan §7.6.
#[derive(Debug)]
pub(crate) struct ReplyError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ReplyError {
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self { status: StatusCode::UNAUTHORIZED, code: "unauthorized", message: message.into() }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self { status: StatusCode::NOT_FOUND, code: "not_found", message: message.into() }
    }

    pub fn method_not_allowed(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::METHOD_NOT_ALLOWED,
            code: "method_not_allowed",
            message: message.into(),
        }
    }
}

impl From<Error> for ReplyError {
    fn from(error: Error) -> Self {
        let status =
            StatusCode::from_u16(error.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        Self { status, code: error.code(), message: error.message().to_owned() }
    }
}

impl IntoResponse for ReplyError {
    fn into_response(self) -> Response {
        let body = ErrorBody {
            error: ErrorDetail {
                status: self.status.as_u16(),
                code: self.code.to_owned(),
                message: self.message,
            },
        };
        (self.status, Json(body)).into_response()
    }
}

/// JSON extractor whose rejections produce the §7.6 `invalid` JSON envelope.
pub(crate) struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
    Json<T>: FromRequest<S, Rejection = JsonRejection>,
{
    type Rejection = ReplyError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(err) => Err(Error::Invalid(err.body_text()).into()),
        }
    }
}

/// Path extractor whose rejections produce the §7.6 `invalid` JSON envelope.
pub(crate) struct ApiPath<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiPath<T>
where
    S: Send + Sync,
    Path<T>: FromRequestParts<S, Rejection = PathRejection>,
{
    type Rejection = ReplyError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Path::<T>::from_request_parts(parts, state).await {
            Ok(Path(value)) => Ok(Self(value)),
            Err(err) => Err(Error::Invalid(err.body_text()).into()),
        }
    }
}

/// Query extractor whose rejections produce the §7.6 `invalid` JSON envelope.
pub(crate) struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    Query<T>: FromRequestParts<S, Rejection = QueryRejection>,
{
    type Rejection = ReplyError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(Self(value)),
            Err(err) => Err(Error::Invalid(err.body_text()).into()),
        }
    }
}

/// Parses an optional boolean query parameter (`true`/`1`/`yes` vs `false`/`0`/`no`/empty).
pub(crate) fn parse_bool_flag(raw: Option<&str>, name: &str) -> Result<bool, ReplyError> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(false);
    };
    match raw.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => Err(Error::Invalid(format!("`{raw}` is not a boolean for `{name}`")).into()),
    }
}

/// Writes the message of an error reply in the language the request asked for (`Accept-Language`):
/// the rules refuse in English, `wzdr_core::refusals` knows the French. Outermost layer, so the
/// door's own refusals (token, host) and the extractors' are spoken too.
pub(crate) async fn speak_the_language_asked(request: Request, next: Next) -> Response {
    let language = request
        .headers()
        .get(ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let response = next.run(request).await;
    let is_json = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|kind| kind.starts_with("application/json"));
    if !response.status().is_client_error() && !response.status().is_server_error()
        || !is_json
        || language.is_none()
    {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, ERROR_BODY_LIMIT).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let spoken = serde_json::from_slice::<serde_json::Value>(&bytes).ok().and_then(|mut json| {
        let message = json.pointer_mut("/error/message")?;
        let said = refusals::localize(message.as_str()?, language.as_deref());
        *message = said.into();
        serde_json::to_vec(&json).ok()
    });
    let bytes = spoken.unwrap_or_else(|| bytes.to_vec());
    parts.headers.remove(CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(bytes))
}

/// An error body is a sentence: anything longer is not one.
const ERROR_BODY_LIMIT: usize = 64 * 1024;
