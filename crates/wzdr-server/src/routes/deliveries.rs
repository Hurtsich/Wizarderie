//! Deliverable routes (plan §14).
//!
//! A delivered file was written by an agent: it is not to be trusted, and it is served by the origin
//! of the page and of the API. [`protect`] is what makes a tab show it as a document that runs
//! nothing and reaches nothing (`docs/security.md`, « A delivered file »).

use std::io::Read;
use std::time::Instant;

use axum::body::Body;
use axum::extract::State;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
    REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use tokio_stream::wrappers::ReceiverStream;
use utoipa::{IntoParams, ToSchema};
use wzdr_core::deliverable::shown_as;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, CardId};
use wzdr_core::ports::{DeliverRequest, Deliverable};

use crate::auth::{CurrentActor, bearer_token};
use crate::codes::TICKET_TTL;
use crate::reply::{ApiJson, ApiPath, ApiQuery, ReplyError};
use crate::sessions::{Resolved, secret};
use crate::state::ServerState;

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct DeliveryBody {
    /// The full path of a file of the card's work folder or worktree.
    pub file: String,
    /// `<domain>/<element>`.
    pub element: String,
    /// What the file is.
    pub what: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct DeliverablesQuery {
    /// The project's slug.
    project: Option<String>,
    /// `1`: the replaced files too.
    all: Option<String>,
}

/// Deliver a file from a card's work folder or worktree.
#[utoipa::path(
    post,
    path = "/api/cards/{id}/deliveries",
    params(("id" = i64, Path, description = "Card id")),
    request_body = DeliveryBody,
    responses(
        (status = 201, description = "Delivered", body = Deliverable),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn deliver(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(card): ApiPath<CardId>,
    ApiJson(body): ApiJson<DeliveryBody>,
) -> Result<(StatusCode, Json<Deliverable>), ReplyError> {
    let parts = body.element.split_once('/').filter(|(_, element)| !element.contains('/'));
    let Some((domain, element)) = parts else {
        return Err(Error::Invalid(format!(
            "`{}` is not an element: write `<domain>/<element>`",
            body.element
        ))
        .into());
    };
    let run = match &actor {
        Actor::Agent { run, .. } => Some(*run),
        _ => None,
    };
    let request = DeliverRequest {
        card,
        run,
        source: body.file,
        domain: domain.to_owned(),
        element: element.to_owned(),
        what: body.what,
        by: actor,
    };
    let delivered = state.engine(move |engine| engine.deliver(&request)).await?;
    Ok((StatusCode::CREATED, Json(delivered)))
}

/// List the deliverables of a project: the current files, or every one with `all=1`.
#[utoipa::path(
    get,
    path = "/api/deliverables",
    params(DeliverablesQuery),
    responses(
        (status = 200, description = "Deliverables", body = Vec<Deliverable>),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<ServerState>,
    ApiQuery(query): ApiQuery<DeliverablesQuery>,
) -> Result<Json<Vec<Deliverable>>, ReplyError> {
    let Some(project) = query.project else {
        return Err(Error::Invalid("name the project: `?project=<slug>`".into()).into());
    };
    let current_only = query.all.as_deref() != Some("1");
    let rows = state.store(move |s| s.deliverables(&project, current_only)).await?;
    let listed = state.engine(move |engine| engine.locate_deliverables(rows)).await?;
    Ok(Json(listed))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeliverableTicket {
    /// The address that opens the file, once: a path of this server.
    pub url: String,
    pub expires_in_secs: u64,
}

/// What a delivered file is served with, refusals included. `sandbox` with no allowance makes it a
/// document of an opaque origin, with no script, no form and no window of its own; `default-src
/// 'none'` lets it load and reach nothing beyond its own styles and `data:` pictures and fonts.
pub(crate) fn protect(headers: &mut HeaderMap) {
    for (name, value) in [
        (
            CONTENT_SECURITY_POLICY,
            "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:",
        ),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (REFERRER_POLICY, "no-referrer"),
        (CACHE_CONTROL, "no-store"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
}

/// What `path` names between `/api/deliverables/` and `/file`, if it is that of a file.
pub(crate) fn file_route(path: &str) -> Option<&str> {
    let named = path.strip_prefix("/api/deliverables/")?.strip_suffix("/file")?;
    (!named.contains('/')).then_some(named)
}

/// What names no number names no file.
fn number(id: &str) -> Result<i64, Error> {
    id.parse().map_err(|_| Error::NotFound(format!("there is no deliverable `{id}` to open")))
}

/// The files are the user's and the lead's to open. An agent reads those of its project where its
/// sandbox shows them, and sees no other project's.
fn may_open(actor: &Actor) -> Result<(), Error> {
    match actor {
        Actor::Agent { .. } => {
            Err(Error::Forbidden("an agent does not open deliverables through the board".into()))
        }
        _ => Ok(()),
    }
}

/// A one-use address for a delivered file, for a tab of its own: a navigation sends no header.
#[utoipa::path(
    post,
    path = "/api/deliverables/{id}/ticket",
    params(("id" = i64, Path, description = "Deliverable id")),
    responses(
        (status = 200, description = "A ticket", body = DeliverableTicket),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "No such file", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn ticket(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    headers: HeaderMap,
    page: Option<Extension<Resolved>>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<DeliverableTicket>, ReplyError> {
    may_open(&actor)?;
    let id = number(&id)?;
    let token = bearer_token(&headers)
        .or_else(|| page.map(|Extension(session)| session.token))
        .ok_or_else(|| ReplyError::unauthorized("missing bearer token"))?;
    // Refused here, where the page can say it, rather than in the tab it opens.
    state.engine(move |engine| engine.deliverable_file(id).map(drop)).await?;
    let ticket = secret().map_err(ReplyError::from)?;
    let url = format!("/api/deliverables/{id}/file?ticket={ticket}");
    state.tickets.add(ticket, token, id, Instant::now());
    Ok(Json(DeliverableTicket { url, expires_in_secs: TICKET_TTL.as_secs() }))
}

/// A delivered file: shown when its kind is one a tab can show without running anything, downloaded
/// otherwise. Asked with a credential like every route, or with a ticket in place of one.
#[utoipa::path(
    get,
    path = "/api/deliverables/{id}/file",
    params(
        ("id" = i64, Path, description = "Deliverable id"),
        ("ticket" = Option<String>, Query, description = "A ticket of this file, in place of a credential"),
    ),
    responses(
        (status = 200, description = "The file", content_type = "application/octet-stream"),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "No such file", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn file(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<String>,
) -> Result<Response, ReplyError> {
    may_open(&actor)?;
    let id = number(&id)?;
    let opened = state.engine(move |engine| engine.deliverable_file(id)).await?;
    let shown = shown_as(&opened.name);
    let mut response = Response::new(stream(opened.file, opened.size));
    let headers = response.headers_mut();
    let kind = shown.unwrap_or("application/octet-stream");
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(CONTENT_LENGTH, HeaderValue::from(opened.size));
    let how = if shown.is_some() { "inline" } else { "attachment" };
    let named = format!("{how}; filename*=UTF-8''{}", percent_encoded(&opened.name));
    let named = HeaderValue::from_str(&named).map_err(|e| Error::Internal(e.to_string()))?;
    headers.insert(CONTENT_DISPOSITION, named);
    Ok(response.into_response())
}

/// The first `size` bytes of the file, read as they are sent: a delivered file may be large.
fn stream(file: std::fs::File, size: u64) -> Body {
    let (send, receive) = tokio::sync::mpsc::channel::<std::io::Result<Vec<u8>>>(4);
    tokio::task::spawn_blocking(move || {
        let mut file = file.take(size);
        loop {
            let mut chunk = vec![0; 64 * 1024];
            let read = file.read(&mut chunk).map(|n| {
                chunk.truncate(n);
                chunk
            });
            let done = read.as_ref().map_or(true, Vec::is_empty);
            if read.as_ref().is_ok_and(Vec::is_empty) || send.blocking_send(read).is_err() || done {
                break;
            }
        }
    });
    Body::from_stream(ReceiverStream::new(receive))
}

/// RFC 5987: every byte but the plain ones, so that no name ends a header or a parameter.
fn percent_encoded(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}
