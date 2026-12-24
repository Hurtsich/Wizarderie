//! The home page's data, the logbook and the mentions' reading (plan §10, §13.1).

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use wzdr_core::dispatch::plan;
use wzdr_core::error::Error;
use wzdr_core::home::{self, Home};
use wzdr_core::logbook::{self, Logbook, MARK_EVENTS, MAX_ITEMS, WINDOWS_HOURS};
use wzdr_core::model::{Actor, CardId};
use wzdr_core::rules;

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiQuery, ReplyError};
use crate::state::ServerState;

const HOUR_MS: i64 = 3_600_000;
/// The page opens on 24 hours.
const DEFAULT_HOURS: u32 = 24;

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct LogbookQuery {
    /// 12, 24 or 72; 24 by default.
    hours: Option<u32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct ReadMentionsBody {
    /// The card whose mentions are read; none: all of them.
    #[schema(value_type = Option<i64>)]
    pub card: Option<CardId>,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ReadMentionsReply {
    pub count: u32,
}

/// What the user and the lead may read here; an agent's token gets nothing.
pub(crate) fn user_or_lead(actor: &Actor) -> Result<(), ReplyError> {
    if !matches!(actor, Actor::Human | Actor::Lead) {
        return Err(Error::Forbidden("only the user or the lead may read this".into()).into());
    }
    Ok(())
}

/// What waits for the user, the sessions at work and the answers given — one projection, served as
/// it is (the page and `wzdr awaiting` compute nothing).
#[utoipa::path(
    get,
    path = "/api/home",
    responses(
        (status = 200, description = "The home page's data", body = Home),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn home(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
) -> Result<Json<Home>, ReplyError> {
    user_or_lead(&actor)?;
    let snapshot = state.engine(|e| e.snapshot()).await?;
    let at = snapshot.now;
    let reasons = plan(&snapshot).why;
    let cards: Vec<_> = snapshot.cards.into_iter().map(|f| f.card).collect();
    // Without a lead session, nobody validates the cards the lead may: they are the user's.
    let lead_present = state.app.watch.present(now());
    let reply = state
        .store(move |s| {
            let requests = s.requests(None, false)?;
            let mentions = s.unread_mentions()?;
            let runs = s.runs(None, true)?;
            let awaiting = home::awaiting(&cards, &reasons, &requests, &mentions);
            Ok(Home {
                count: home::count(&awaiting, lead_present),
                awaiting,
                answers: home::answers(&requests, &cards, at),
                sessions: home::sessions(&runs, &cards),
                lead_present,
                last_event: s.last_event_id()?,
            })
        })
        .await?;
    Ok(Json(reply))
}

/// The runs and the marks of a window that ends now.
#[utoipa::path(
    get,
    path = "/api/logbook",
    params(LogbookQuery),
    responses(
        (status = 200, description = "The window's spans and marks", body = Logbook),
        (status = 400, description = "Invalid window", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn logbook(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiQuery(query): ApiQuery<LogbookQuery>,
) -> Result<Json<Logbook>, ReplyError> {
    user_or_lead(&actor)?;
    let hours = query.hours.unwrap_or(DEFAULT_HOURS);
    if !WINDOWS_HOURS.contains(&hours) {
        return Err(Error::Invalid(
            "`hours` is 12, 24 or 72: the logbook has three windows".into(),
        )
        .into());
    }
    let to = now();
    let from = to - i64::from(hours) * HOUR_MS;
    let book = state
        .store(move |s| {
            // One more than the ceiling, so that `build` can say it was exceeded.
            let runs = s.runs_between(from, to, MAX_ITEMS + 1)?;
            let events = s.events_between(from, to, &MARK_EVENTS, MAX_ITEMS + 1)?;
            Ok(logbook::build(&runs, &events, from, to))
        })
        .await?;
    Ok(Json(book))
}

/// Mark the unread mentions of a card, or all of them, read (the user alone).
#[utoipa::path(
    post,
    path = "/api/mentions/read",
    request_body = ReadMentionsBody,
    responses(
        (status = 200, description = "How many were read", body = ReadMentionsReply),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "No such card", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn read_mentions(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiJson(body): ApiJson<ReadMentionsBody>,
) -> Result<Json<ReadMentionsReply>, ReplyError> {
    rules::check_read_mentions(&actor)?;
    let at = now();
    let count = state.store(move |s| s.read_mentions(&actor, body.card, at)).await?;
    Ok(Json(ReadMentionsReply { count }))
}
