//! The user's notepad (plan §10.2, §13.1): the user and the lead; an agent's token gets 403 (GC18).

use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};
use wzdr_core::model::{Card, Note, NoteId};

use crate::auth::CurrentActor;
use crate::clock::now;
use crate::reply::{ApiJson, ApiPath, ApiQuery, ReplyError, parse_bool_flag};
use crate::state::ServerState;

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct NotesQuery {
    /// Only the notes still open.
    open: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct NewNote {
    pub text: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct PromoteNote {
    /// The project's slug.
    pub project: String,
    /// The card's title; default: the note's first line.
    pub title: Option<String>,
}

/// The notes, newest first.
#[utoipa::path(
    get,
    path = "/api/notes",
    params(NotesQuery),
    responses(
        (status = 200, description = "Notes", body = Vec<Note>),
        (status = 400, description = "Invalid query", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiQuery(query): ApiQuery<NotesQuery>,
) -> Result<Json<Vec<Note>>, ReplyError> {
    let open = parse_bool_flag(query.open.as_deref(), "open")?;
    Ok(Json(state.store(move |s| s.notes(&actor, open)).await?))
}

/// Add a note.
#[utoipa::path(
    post,
    path = "/api/notes",
    request_body = NewNote,
    responses(
        (status = 200, description = "The note", body = Note),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn add(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiJson(body): ApiJson<NewNote>,
) -> Result<Json<Note>, ReplyError> {
    let at = now();
    Ok(Json(state.store(move |s| s.add_note(&actor, &body.text, at)).await?))
}

/// Make a card of the backlog of a note: the note is closed and points at it.
#[utoipa::path(
    post,
    path = "/api/notes/{id}/card",
    params(("id" = i64, Path, description = "Note id")),
    request_body = PromoteNote,
    responses(
        (status = 200, description = "The card", body = Card),
        (status = 400, description = "Invalid", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "The note is closed", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn promote(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<NoteId>,
    ApiJson(body): ApiJson<PromoteNote>,
) -> Result<Json<Card>, ReplyError> {
    let at = now();
    let card = state
        .store(move |s| s.promote_note(&actor, id, &body.project, body.title.as_deref(), at))
        .await?;
    Ok(Json(card))
}

/// Discard a note.
#[utoipa::path(
    post,
    path = "/api/notes/{id}/discard",
    params(("id" = i64, Path, description = "Note id")),
    responses(
        (status = 200, description = "The closed note", body = Note),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
        (status = 409, description = "The note is closed", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn discard(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<NoteId>,
) -> Result<Json<Note>, ReplyError> {
    let at = now();
    Ok(Json(state.store(move |s| s.discard_note(&actor, id, at)).await?))
}
