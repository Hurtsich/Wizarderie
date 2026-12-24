//! Journal query and live SSE stream (plan §13.2).

use std::convert::Infallible;
use std::sync::Arc;

use axum::Extension;
use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::response::sse::{Event as SseEvent, Sse};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{mpsc, watch};
use tokio_stream::wrappers::ReceiverStream;
use utoipa::IntoParams;
use wzdr_core::error::Error;
use wzdr_core::model::{CardId, Event, EventId};
use wzdr_store::{EventFilter, Store};

use crate::auth::SessionEnd;
use crate::reply::{ApiQuery, ReplyError};
use crate::state::{ServerState, wait_shutdown};
use crate::stream::commented;

const DEFAULT_EVENTS_LIMIT: usize = 200;
const MAX_EVENTS_LIMIT: usize = 1000;
const STREAM_BATCH: usize = 500;

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct EventsQuery {
    #[param(value_type = Option<i64>)]
    after: Option<EventId>,
    limit: Option<usize>,
    /// The last n events, ascending (at most 1000); not with `after`.
    tail: Option<usize>,
    /// Read the journal backwards: the events before this one, newest first.
    #[param(value_type = Option<i64>)]
    before: Option<EventId>,
    /// A kind (`card.moved`), or a family written with its dot (`run.`).
    kind: Option<String>,
    #[param(value_type = Option<i64>)]
    card: Option<CardId>,
    /// A project's slug.
    project: Option<String>,
    actor: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct StreamQuery {
    #[param(value_type = Option<i64>)]
    after: Option<EventId>,
}

/// Read journal events after `after`, ascending; or, with a filter, a page of them newest first.
#[utoipa::path(
    get,
    path = "/api/events",
    params(EventsQuery),
    responses(
        (status = 200, description = "Events after cursor, ascending; filtered: before it, newest first", body = Vec<Event>),
        (status = 400, description = "A filter with `after` or `tail`", body = crate::reply::ErrorBody),
        (status = 404, description = "No such project", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<ServerState>,
    ApiQuery(query): ApiQuery<EventsQuery>,
) -> Result<Json<Vec<Event>>, ReplyError> {
    // Any of the five narrows the journal and reads it backwards, newest first; none: today's answers.
    let filtered = query.before.is_some()
        || query.kind.is_some()
        || query.card.is_some()
        || query.project.is_some()
        || query.actor.is_some();
    if filtered {
        if query.after.is_some() || query.tail.is_some() {
            return Err(Error::Invalid(
                "a filter and `after` or `tail` are two ways to read the journal: give one".into(),
            )
            .into());
        }
        let limit = query.limit.unwrap_or(DEFAULT_EVENTS_LIMIT).clamp(1, MAX_EVENTS_LIMIT);
        let events = state.store(move |s| filtered_page(s, query, limit)).await?;
        return Ok(Json(events));
    }
    if let Some(tail) = query.tail {
        if query.after.is_some() {
            return Err(Error::Invalid(
                "`tail` and `after` are two ways to read the journal: give one".into(),
            )
            .into());
        }
        let tail = tail.clamp(1, MAX_EVENTS_LIMIT);
        return Ok(Json(state.store(move |s| s.last_events(tail)).await?));
    }
    let after = query.after.unwrap_or(0);
    let limit = query.limit.unwrap_or(DEFAULT_EVENTS_LIMIT).clamp(1, MAX_EVENTS_LIMIT);
    let events = state.store(move |s| s.events_after(after, limit)).await?;
    Ok(Json(events))
}

/// Distinct event families present in the entire journal, each written with its dot (`run.`), sorted.
#[utoipa::path(
    get,
    path = "/api/events/families",
    responses(
        (status = 200, description = "Distinct event families in the journal, sorted", body = Vec<String>),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn families(
    State(state): State<ServerState>,
) -> Result<Json<Vec<String>>, ReplyError> {
    Ok(Json(state.store(Store::event_families).await?))
}

/// The page of the journal a filter asks for; an unknown project is a 404.
fn filtered_page(store: &Store, query: EventsQuery, limit: usize) -> Result<Vec<Event>, Error> {
    let project = match &query.project {
        Some(slug) => Some(
            store
                .projects()?
                .into_iter()
                .find(|p| p.slug == *slug)
                .ok_or_else(|| Error::NotFound(format!("there is no project `{slug}`")))?
                .id,
        ),
        None => None,
    };
    store.events_page(&EventFilter {
        before: query.before,
        kind: query.kind,
        card: query.card,
        project,
        actor: query.actor,
        limit,
    })
}

/// Live SSE stream of journal events after `after`: comments trail each burst, then one every 15 s.
#[utoipa::path(
    get,
    path = "/api/stream",
    params(StreamQuery),
    responses(
        (status = 200, description = "Server-Sent Events journal stream", content_type = "text/event-stream"),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn stream(
    State(state): State<ServerState>,
    headers: HeaderMap,
    signed_in_for: Option<Extension<SessionEnd>>,
    ApiQuery(query): ApiQuery<StreamQuery>,
) -> impl IntoResponse {
    let last_event_id = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<EventId>().ok());
    let after = last_event_id.or(query.after).unwrap_or(0);

    // Subscribe to live broadcasts before reading the journal so no committed event falls in between.
    let mut broadcast_rx = state.broadcast.subscribe();
    let mut shutdown_rx = state.shutdown.subscribe();
    let mut session_end = signed_in_for.map(|Extension(SessionEnd(rx))| rx);
    let store = Arc::clone(&state.app.store);
    let (tx, rx) = mpsc::channel::<Result<SseEvent, Infallible>>(128);

    tokio::spawn(async move {
        if *shutdown_rx.borrow() {
            return;
        }
        let mut last_id = after;
        if !replay_or_shutdown(&store, &tx, &mut last_id, &mut shutdown_rx).await {
            return;
        }
        loop {
            tokio::select! {
                () = wait_shutdown(&mut shutdown_rx) => break,
                // The session of the cookie signed out: nothing waits for this client.
                () = wait_session_end(&mut session_end) => break,
                recv = broadcast_rx.recv() => {
                    match recv {
                        Ok(event) => {
                            if event.id <= last_id {
                                continue;
                            }
                            last_id = event.id;
                            if !send_or_shutdown(&tx, &event, &mut shutdown_rx).await {
                                break;
                            }
                        }
                        Err(RecvError::Lagged(_)) => {
                            if !replay_or_shutdown(&store, &tx, &mut last_id, &mut shutdown_rx).await {
                                break;
                            }
                        }
                        Err(RecvError::Closed) => break,
                    }
                }
            }
        }
    });

    // The comments are the stream's own: after the replay as after a live event (`stream::commented`).
    Sse::new(commented(ReceiverStream::new(rx)))
}

/// Resolves when the session of this stream ends (a sign-out); never, for a token of the command
/// line or of the desktop shell.
async fn wait_session_end(rx: &mut Option<watch::Receiver<bool>>) {
    match rx {
        Some(rx) => {
            let _ = rx.wait_for(|&ended| ended).await;
        }
        None => std::future::pending::<()>().await,
    }
}

async fn replay_or_shutdown(
    store: &Arc<Store>,
    tx: &mpsc::Sender<Result<SseEvent, Infallible>>,
    last_id: &mut EventId,
    shutdown_rx: &mut watch::Receiver<bool>,
) -> bool {
    tokio::select! {
        () = wait_shutdown(shutdown_rx) => false,
        ok = replay_after(store, tx, last_id) => ok,
    }
}

async fn send_or_shutdown(
    tx: &mpsc::Sender<Result<SseEvent, Infallible>>,
    event: &Event,
    shutdown_rx: &mut watch::Receiver<bool>,
) -> bool {
    tokio::select! {
        () = wait_shutdown(shutdown_rx) => false,
        ok = send_event(tx, event) => ok,
    }
}

async fn replay_after(
    store: &Arc<Store>,
    tx: &mpsc::Sender<Result<SseEvent, Infallible>>,
    last_id: &mut EventId,
) -> bool {
    loop {
        let store_clone = Arc::clone(store);
        let cursor = *last_id;
        let batch =
            tokio::task::spawn_blocking(move || store_clone.events_after(cursor, STREAM_BATCH))
                .await
                .unwrap_or_else(|e| Err(Error::Internal(format!("blocking task failed: {e}"))));
        let Ok(events) = batch else {
            return false;
        };
        let count = events.len();
        for event in events {
            if event.id <= *last_id {
                continue;
            }
            *last_id = event.id;
            if !send_event(tx, &event).await {
                return false;
            }
        }
        if count < STREAM_BATCH {
            return true;
        }
    }
}

async fn send_event(tx: &mpsc::Sender<Result<SseEvent, Infallible>>, event: &Event) -> bool {
    let Ok(sse) = SseEvent::default().id(event.id.to_string()).json_data(event) else {
        return true;
    };
    tx.send(Ok(sse)).await.is_ok()
}
