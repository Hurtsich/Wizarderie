//! What a card changes in its repository: the commits, the files, then one file's lines at a time.

use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use utoipa::IntoParams;
use wzdr_core::changes::{CardChanges, FileLines};
use wzdr_core::model::CardId;

use crate::auth::CurrentActor;
use crate::reply::{ApiPath, ApiQuery, ReplyError};
use crate::routes::home::user_or_lead;
use crate::state::ServerState;

#[derive(Debug, Deserialize, IntoParams)]
pub(crate) struct FileQuery {
    /// The file, as the list of changes names it.
    path: String,
    /// The name it had, for a file renamed.
    from: Option<String>,
}

/// The commits and the files of a card: its branch before the merge, what the main branch took
/// after (user or lead). What git cannot tell is a state, not an error.
#[utoipa::path(
    get,
    path = "/api/cards/{id}/changes",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 200, description = "What the card changes", body = CardChanges),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
) -> Result<Json<CardChanges>, ReplyError> {
    // An agent has its own worktree, and nothing to read in another card's.
    user_or_lead(&actor)?;
    Ok(Json(state.engine(move |e| e.card_changes(id)).await?))
}

/// The lines one file of a card changes (user or lead).
#[utoipa::path(
    get,
    path = "/api/cards/{id}/changes/file",
    params(("id" = i64, Path, description = "Card id"), FileQuery),
    responses(
        (status = 200, description = "The lines", body = FileLines),
        (status = 400, description = "Invalid query", body = crate::reply::ErrorBody),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
        (status = 404, description = "Not found", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn file(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
    ApiPath(id): ApiPath<CardId>,
    ApiQuery(query): ApiQuery<FileQuery>,
) -> Result<Json<FileLines>, ReplyError> {
    user_or_lead(&actor)?;
    let lines =
        state.engine(move |e| e.card_file_lines(id, &query.path, query.from.as_deref())).await?;
    Ok(Json(lines))
}
