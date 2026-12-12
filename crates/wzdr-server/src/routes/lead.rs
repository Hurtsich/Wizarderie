//! Lead inbox, long-poll watch, session tracking, and launch spec (plan §11.3, §13.2).

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::Instant;
use utoipa::{IntoParams, ToSchema};
use wzdr_core::dispatch::plan;
use wzdr_core::error::Error;
use wzdr_core::lead::{digest, notices};

use wzdr_core::model::{Actor, Card, CardId, Event, EventId, Request};
use wzdr_core::notice::Notice;
use wzdr_core::ports::{EnginePort, LeadLaunch};
use wzdr_store::Store;

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiQuery, ReplyError};
use crate::state::{ServerState, wait_shutdown};

const DEFAULT_WAIT_SECS: u64 = 1_800;
const MAX_WAIT_SECS: u64 = 3_600;
const INBOX_BATCH: usize = 1_000;

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct LeadInboxResponse {
    pub notices: Vec<Notice>,
    pub digest: String,
    #[schema(value_type = i64)]
    pub cursor: EventId,
    /// The answers still to apply (plan §9.3): reminders that ride on a digest, not notices —
    /// acknowledging the inbox does not remove them, applying does.
    pub unapplied: Vec<Request>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct AckInboxBody {
    #[schema(value_type = i64)]
    pub cursor: EventId,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct AckInboxResponse {
    #[schema(value_type = i64)]
    pub cursor: EventId,
}

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct WaitQuery {
    timeout: Option<u64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct LeadSessionBody {
    pub harness: String,
    pub session: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct LeadSessionResponse {
    pub present: bool,
}

fn events_after_all(store: &Store, mut cursor: EventId) -> Result<Vec<Event>, Error> {
    let mut all = Vec::new();
    loop {
        let batch = store.events_after(cursor, INBOX_BATCH)?;
        let count = batch.len();
        if let Some(last) = batch.last() {
            cursor = last.id;
        }
        all.extend(batch);
        if count < INBOX_BATCH {
            return Ok(all);
        }
    }
}

pub(crate) fn collect_inbox(
    store: &Store,
    engine: &dyn EnginePort,
) -> Result<LeadInboxResponse, Error> {
    let lead = store.lead_state()?;
    let events = events_after_all(store, lead.cursor)?;
    let unapplied = store.unapplied()?;
    if events.is_empty() {
        return Ok(LeadInboxResponse {
            notices: Vec::new(),
            digest: String::new(),
            cursor: lead.cursor,
            unapplied,
        });
    }
    let cursor = events.last().map_or(lead.cursor, |e| e.id);
    let snapshot = engine.snapshot()?;
    let planned = plan(&snapshot);
    let authors: BTreeMap<CardId, String> = snapshot
        .cards
        .iter()
        .filter_map(|f| Some((f.card.id, f.author_harness.clone()?)))
        .collect();
    let cards: Vec<Card> = snapshot.cards.into_iter().map(|f| f.card).collect();
    let list = notices(&events, &cards, &planned.why, &authors, &snapshot.settings);
    let text = digest(&list);
    Ok(LeadInboxResponse { notices: list, digest: text, cursor, unapplied })
}

fn require_lead_only(actor: &Actor) -> Result<(), ReplyError> {
    if *actor != Actor::Lead {
        return Err(Error::Forbidden("only the lead may perform this action".into()).into());
    }
    Ok(())
}

fn require_user_or_lead(actor: &Actor) -> Result<(), ReplyError> {
    if !matches!(actor, Actor::Human | Actor::Lead) {
        return Err(Error::Forbidden("only the user or the lead may read this".into()).into());
    }
    Ok(())
}

/// Pending notices for the lead since its cursor (user or lead).
#[utoipa::path(
    get,
    path = "/api/lead/inbox",
    responses(
        (status = 200, description = "Lead notices", body = LeadInboxResponse),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn inbox(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
) -> Result<Json<LeadInboxResponse>, ReplyError> {
    require_user_or_lead(&actor)?;
    let engine = Arc::clone(&state.app.engine);
    let reply = state.store(move |s| collect_inbox(s, engine.as_ref())).await?;
    Ok(Json(reply))
}

/// Advance the lead's cursor (never backwards; lead only).
#[utoipa::path(
    post,
    path = "/api/lead/inbox/ack",
    request_body = AckInboxBody,
    responses(
        (status = 200, description = "Cursor updated", body = AckInboxResponse),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn ack(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiJson(body): ApiJson<AckInboxBody>,
) -> Result<Json<AckInboxResponse>, ReplyError> {
    require_lead_only(&actor)?;
    let timestamp = now();
    let cursor = state
        .store(move |s| {
            s.set_lead_cursor(body.cursor, timestamp)?;
            Ok(s.lead_state()?.cursor)
        })
        .await?;
    Ok(Json(AckInboxResponse { cursor }))
}

/// Long-poll for pending lead notices; returns 204 at timeout (capped at 3 600 s; lead only).
#[utoipa::path(
    get,
    path = "/api/lead/wait",
    params(WaitQuery),
    responses(
        (status = 200, description = "Notices arrived", body = LeadInboxResponse),
        (status = 204, description = "Timed out without notices"),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn wait(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiQuery(query): ApiQuery<WaitQuery>,
) -> Result<Response, ReplyError> {
    require_lead_only(&actor)?;
    let secs = query.timeout.unwrap_or(DEFAULT_WAIT_SECS).min(MAX_WAIT_SECS);
    let deadline = Instant::now() + Duration::from_secs(secs);

    let _guard = state.app.watch.arm();
    state.app.watch.seen(now());
    let mut rx = state.broadcast.subscribe();
    let mut shutdown_rx = state.shutdown.subscribe();

    loop {
        if *shutdown_rx.borrow() {
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
        let engine = Arc::clone(&state.app.engine);
        let inbox = state.store(move |s| collect_inbox(s, engine.as_ref())).await?;
        if !inbox.notices.is_empty() {
            state.app.watch.seen(now());
            return Ok((StatusCode::OK, Json(inbox)).into_response());
        }
        if Instant::now() >= deadline {
            state.app.watch.seen(now());
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
        tokio::select! {
            () = wait_shutdown(&mut shutdown_rx) => {
                return Ok(StatusCode::NO_CONTENT.into_response());
            }
            () = tokio::time::sleep_until(deadline) => {
                state.app.watch.seen(now());
                return Ok(StatusCode::NO_CONTENT.into_response());
            }
            recv = rx.recv() => {
                match recv {
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => {
                        return Ok(StatusCode::NO_CONTENT.into_response());
                    }
                }
            }
        }
    }
}

/// Record the lead's harness and session id, marking the lead present (lead only).
#[utoipa::path(
    post,
    path = "/api/lead/session",
    request_body = LeadSessionBody,
    responses(
        (status = 200, description = "Session recorded", body = LeadSessionResponse),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn session(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiJson(body): ApiJson<LeadSessionBody>,
) -> Result<Json<LeadSessionResponse>, ReplyError> {
    require_lead_only(&actor)?;
    let timestamp = now();
    state.store(move |s| s.set_lead_session(&body.harness, &body.session, timestamp)).await?;
    state.app.watch.seen(timestamp);
    Ok(Json(LeadSessionResponse { present: true }))
}

/// Launch specification for the lead's terminal session (user or lead).
#[utoipa::path(
    get,
    path = "/api/lead/spec",
    responses(
        (status = 200, description = "Lead launch specification", body = LeadLaunch),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn spec(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
) -> Result<Json<LeadLaunch>, ReplyError> {
    require_user_or_lead(&actor)?;
    let launch = state.engine(|e| e.lead_launch()).await?;
    Ok(Json(launch))
}
