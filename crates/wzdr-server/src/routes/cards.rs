//! Card routes.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use wzdr_core::dispatch::plan;
use wzdr_core::error::Error;
use wzdr_core::home;
use wzdr_core::model::{
    Actor, Card, CardId, CardPatch, Comment, NewCard, NewFreeze, NewGesture, NewRequest, Priority,
    Request, RequestId, Run, RunKind, Status, Verdict,
};
use wzdr_core::rules;
use wzdr_core::snapshot::Why;
use wzdr_store::CardFilter;

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiPath, ApiQuery, ReplyError, parse_bool_flag};
use crate::state::ServerState;

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct CardsQuery {
    project: Option<String>,
    status: Option<String>,
    archived: Option<String>,
    /// Only the cards assigned to, or reviewed by, this name.
    holder: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct CreateCardBody {
    pub project: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub status: Option<Status>,
    pub priority: Option<Priority>,
    pub assignee: Option<String>,
    pub reviewer: Option<String>,
    #[schema(value_type = Option<i64>)]
    pub parent_id: Option<CardId>,
    #[serde(default)]
    pub proposal: bool,
    /// A repository more of the project, by name; left out: the parent's, else the project's own.
    pub repo: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct CardDetail {
    #[serde(flatten)]
    pub card: Card,
    pub running: Option<Run>,
    pub comment_count: usize,
    pub sub_cards: Vec<Card>,
}

/// A card of a list, with the one fact a tile needs beside the card's own fields.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct CardListed {
    #[serde(flatten)]
    pub card: Card,
    /// The card's entry had its run and it was stopped: nothing starts on its own again, and
    /// someone has to relaunch it.
    pub stopped: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct MoveCardBody {
    pub to: Status,
    pub position: Option<f64>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct ReviewCardBody {
    pub verdict: Verdict,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct FreezeCardBody {
    pub reason: String,
    #[serde(default)]
    #[schema(value_type = Vec<i64>)]
    pub until_cards: Vec<CardId>,
    #[schema(value_type = Option<i64>)]
    pub until_request: Option<RequestId>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct ProposalBody {
    pub accept: bool,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct CommentBody {
    pub body: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct WhyResponse {
    pub why: Why,
    pub sentence: String,
}

/// List cards filtered by project, status, and archived state.
#[utoipa::path(
    get,
    path = "/api/cards",
    params(CardsQuery),
    responses(
        (status = 200, description = "The cards, each with the fact a tile needs", body = Vec<CardListed>),
        (status = 400, description = "Invalid filter", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Project not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<ServerState>,
    ApiQuery(query): ApiQuery<CardsQuery>,
) -> Result<Json<Vec<CardListed>>, ReplyError> {
    let project = query.project.filter(|s| !s.is_empty());
    let status = match query.status.as_deref().filter(|s| !s.is_empty()) {
        Some(raw) => Some(
            serde_json::from_value::<Status>(serde_json::Value::String(raw.to_owned()))
                .map_err(|_| Error::Invalid(format!("`{raw}` is not a card status")))?,
        ),
        None => None,
    };
    let archived = parse_bool_flag(query.archived.as_deref(), "archived")?;
    let holder = query.holder.filter(|name| !name.is_empty());
    let filter = CardFilter { project, status, archived, holder };
    let cards = state.store(move |s| s.cards(&filter)).await?;
    // The reason of each card, as the dispatcher sees it: the one fact a tile shows that the card's
    // own fields do not hold.
    let why = plan(&state.engine(|e| e.snapshot()).await?).why;
    let listed = cards
        .into_iter()
        .map(|card| CardListed { stopped: why.get(&card.id).is_some_and(home::stopped_run), card })
        .collect();
    Ok(Json(listed))
}

/// Create a card (or proposal from an agent).
#[utoipa::path(
    post,
    path = "/api/cards",
    request_body = CreateCardBody,
    responses(
        (status = 201, description = "Created card", body = Card),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn create(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiJson(body): ApiJson<CreateCardBody>,
) -> Result<(StatusCode, Json<Card>), ReplyError> {
    let new = NewCard {
        project: body.project,
        title: body.title,
        description: body.description,
        status: body.status,
        priority: body.priority,
        assignee: body.assignee,
        reviewer: body.reviewer,
        parent_id: body.parent_id,
        proposal: body.proposal,
    };
    let timestamp = now();
    let repo = body.repo;
    let card =
        state.store(move |s| s.create_card_on(&actor, &new, repo.as_deref(), timestamp)).await?;
    state.app.engine.poke();
    Ok((StatusCode::CREATED, Json(card)))
}

/// Get a card with its active run, comment count and sub-cards.
#[utoipa::path(
    get,
    path = "/api/cards/{id}",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "Card detail", body = CardDetail),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<ServerState>,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<CardDetail>, ReplyError> {
    let detail = state
        .store(move |s| {
            let card = s.card(id)?;
            let running = s.runs(Some(id), true)?.into_iter().next();
            let comment_count = s.comments(id)?.len();
            let sub_cards = s
                .cards(&CardFilter::default())?
                .into_iter()
                .filter(|c| c.parent_id == Some(id))
                .collect();
            Ok(CardDetail { card, running, comment_count, sub_cards })
        })
        .await?;
    Ok(Json(detail))
}

/// Edit a card's fields (user or lead).
#[utoipa::path(
    patch,
    path = "/api/cards/{id}",
    params(("id" = i64, Path, description = "Card id")),
    request_body = CardPatch,
    responses(
        (status = 200, description = "Updated card", body = Card),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
    ApiJson(patch): ApiJson<CardPatch>,
) -> Result<Json<Card>, ReplyError> {
    let timestamp = now();
    let card = state.store(move |s| s.update_card(&actor, id, &patch, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(card))
}

/// Move a card to another column or position (validates when moving to `done`).
#[utoipa::path(
    post,
    path = "/api/cards/{id}/move",
    params(("id" = i64, Path, description = "Card id")),
    request_body = MoveCardBody,
    responses(
        (status = 200, description = "Moved card", body = Card),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn move_card(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
    ApiJson(body): ApiJson<MoveCardBody>,
) -> Result<Json<Card>, ReplyError> {
    // An agent hands over a clean worktree: it is still there to commit, delete or ignore.
    if let Actor::Agent { card: own, kind: RunKind::Work, run, .. } = &actor
        && *own == id
        && body.to == Status::Review
        && state.store(move |s| s.card(id)).await?.status == Status::InProgress
    {
        let run = *run;
        let files = state.engine(move |e| e.uncommitted(id, run)).await?;
        rules::check_handover(id, &files).map_err(ReplyError::from)?;
    }
    let tip = match (body.to, &actor) {
        (Status::Done, Actor::Human | Actor::Lead) => {
            state.engine(move |e| e.branch_tip(id)).await?
        }
        _ => None,
    };
    let timestamp = now();
    let card = state
        .store(move |s| s.move_card(&actor, id, body.to, body.position, tip.as_deref(), timestamp))
        .await?;
    state.app.engine.poke();
    Ok(Json(card))
}

/// Assign a card to oneself and put it in progress (user or lead).
#[utoipa::path(
    post,
    path = "/api/cards/{id}/take",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "Taken card", body = Card),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn take(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<Card>, ReplyError> {
    let timestamp = now();
    let card = state.store(move |s| s.take_card(&actor, id, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(card))
}

/// Submit a review verdict (`approve` or `changes`).
#[utoipa::path(
    post,
    path = "/api/cards/{id}/review",
    params(("id" = i64, Path, description = "Card id")),
    request_body = ReviewCardBody,
    responses(
        (status = 200, description = "Reviewed card", body = Card),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn review(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
    ApiJson(body): ApiJson<ReviewCardBody>,
) -> Result<Json<Card>, ReplyError> {
    let tip = match &actor {
        Actor::Agent { card: own, kind: RunKind::Review, run, .. } if *own == id => {
            let run = *run;
            state.engine(move |e| e.reviewed_sha(run)).await?
        }
        Actor::Human | Actor::Lead => state.engine(move |e| e.branch_tip(id)).await?,
        _ => None,
    };
    let timestamp = now();
    let card = state
        .store(move |s| {
            s.review_card(
                &actor,
                id,
                body.verdict,
                body.comment.as_deref(),
                tip.as_deref(),
                timestamp,
            )
        })
        .await?;
    state.app.engine.poke();
    Ok(Json(card))
}

/// Freeze a card with a reason and optional thaw triggers.
#[utoipa::path(
    post,
    path = "/api/cards/{id}/freeze",
    params(("id" = i64, Path, description = "Card id")),
    request_body = FreezeCardBody,
    responses(
        (status = 200, description = "Frozen card", body = Card),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn freeze(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
    ApiJson(body): ApiJson<FreezeCardBody>,
) -> Result<Json<Card>, ReplyError> {
    let new = NewFreeze {
        reason: body.reason,
        until_cards: body.until_cards,
        until_request: body.until_request,
    };
    let timestamp = now();
    let card = state.store(move |s| s.freeze_card(&actor, id, &new, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(card))
}

/// Thaw a frozen card by hand.
#[utoipa::path(
    post,
    path = "/api/cards/{id}/unfreeze",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "Thawed card", body = Card),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn unfreeze(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<Card>, ReplyError> {
    let timestamp = now();
    let card = state.store(move |s| s.unfreeze_card(&actor, id, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(card))
}

/// Relaunch a card (new entry, resets rework rounds).
#[utoipa::path(
    post,
    path = "/api/cards/{id}/relaunch",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "Relaunched card", body = Card),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn relaunch(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<Card>, ReplyError> {
    let timestamp = now();
    let card = state.store(move |s| s.relaunch_card(&actor, id, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(card))
}

/// Archive a card.
#[utoipa::path(
    post,
    path = "/api/cards/{id}/archive",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "Archived card", body = Card),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn archive(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<Card>, ReplyError> {
    let timestamp = now();
    let card = state.store(move |s| s.archive_card(&actor, id, timestamp)).await?;
    state.app.engine.poke();
    Ok(Json(card))
}

/// Accept or dismiss a proposed card.
#[utoipa::path(
    post,
    path = "/api/cards/{id}/proposal",
    params(("id" = i64, Path, description = "Card id")),
    request_body = ProposalBody,
    responses(
        (status = 200, description = "Triaged card", body = Card),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn proposal(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
    ApiJson(body): ApiJson<ProposalBody>,
) -> Result<Json<Card>, ReplyError> {
    let timestamp = now();
    let card = state
        .store(move |s| s.triage_proposal(&actor, id, body.accept, body.note.as_deref(), timestamp))
        .await?;
    Ok(Json(card))
}

/// List comments of a card, oldest first.
#[utoipa::path(
    get,
    path = "/api/cards/{id}/comments",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "Comments", body = Vec<Comment>),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn comments(
    State(state): State<ServerState>,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<Vec<Comment>>, ReplyError> {
    let list = state.store(move |s| s.comments(id)).await?;
    Ok(Json(list))
}

/// Post a comment on a card.
#[utoipa::path(
    post,
    path = "/api/cards/{id}/comments",
    params(("id" = i64, Path, description = "Card id")),
    request_body = CommentBody,
    responses(
        (status = 201, description = "Created comment", body = Comment),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn post_comment(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
    ApiJson(body): ApiJson<CommentBody>,
) -> Result<(StatusCode, Json<Comment>), ReplyError> {
    let timestamp = now();
    let comment = state.store(move |s| s.comment(&actor, id, &body.body, timestamp)).await?;
    Ok((StatusCode::CREATED, Json(comment)))
}

/// Explain why a card will or will not start.
#[utoipa::path(
    get,
    path = "/api/cards/{id}/why",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "Dispatcher reason", body = WhyResponse),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn why(
    State(state): State<ServerState>,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<WhyResponse>, ReplyError> {
    let snapshot = state.engine(|e| e.snapshot()).await?;
    let mut planned = plan(&snapshot);
    let why = match planned.why.remove(&id) {
        Some(why) => why,
        None => {
            let _card = state.store(move |s| s.card(id)).await?;
            Why::Backlog
        }
    };
    let sentence = why.sentence();
    Ok(Json(WhyResponse { why, sentence }))
}

/// List runs of a card, newest first.
#[utoipa::path(
    get,
    path = "/api/cards/{id}/runs",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "Runs", body = Vec<Run>),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn runs(
    State(state): State<ServerState>,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<Vec<Run>>, ReplyError> {
    let list = state
        .store(move |s| {
            s.card(id)?;
            s.runs(Some(id), false)
        })
        .await?;
    Ok(Json(list))
}

/// List requests asked on a card, oldest first.
#[utoipa::path(
    get,
    path = "/api/cards/{id}/requests",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "Requests", body = Vec<Request>),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn requests(
    State(state): State<ServerState>,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<Vec<Request>>, ReplyError> {
    let list = state
        .store(move |s| {
            s.card(id)?;
            s.requests(Some(id), false)
        })
        .await?;
    Ok(Json(list))
}

/// Ask a request on a card, optionally freezing it until answered.
#[utoipa::path(
    post,
    path = "/api/cards/{id}/requests",
    params(("id" = i64, Path, description = "Card id")),
    request_body = NewRequest,
    responses(
        (status = 201, description = "Created request", body = Request),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn ask(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
    ApiJson(new): ApiJson<NewRequest>,
) -> Result<(StatusCode, Json<Request>), ReplyError> {
    let freeze = new.freeze;
    let timestamp = now();
    let request = state.store(move |s| s.ask(&actor, id, &new, timestamp)).await?;
    if freeze {
        state.app.engine.poke();
    }
    Ok((StatusCode::CREATED, Json(request)))
}

/// Ask the user for a gesture: a card assigned to them, which the asking card may wait for.
#[utoipa::path(
    post,
    path = "/api/cards/{id}/gestures",
    params(("id" = i64, Path, description = "The asking card's id")),
    request_body = NewGesture,
    responses(
        (status = 201, description = "The gesture, a card", body = Card),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "Conflict", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn gesture(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
    ApiJson(new): ApiJson<NewGesture>,
) -> Result<(StatusCode, Json<Card>), ReplyError> {
    let timestamp = now();
    let card = state.store(move |s| s.ask_gesture(&actor, id, &new, timestamp)).await?;
    state.app.engine.poke();
    Ok((StatusCode::CREATED, Json(card)))
}
