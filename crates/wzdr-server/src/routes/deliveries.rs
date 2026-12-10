//! Deliverable routes — declared here, implemented by C16 (plan §14, §17).

use wzdr_core::error::Error;
use wzdr_core::model::CardId;

use crate::reply::{ApiPath, ReplyError};

/// Deliver a file from a card's work folder or worktree (not built yet; C16).
#[utoipa::path(
    post,
    path = "/api/cards/{id}/deliveries",
    params(("id" = i64, Path, description = "Card id")),
    responses(
        (status = 500, description = "Not built yet", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn deliver(ApiPath(_id): ApiPath<CardId>) -> Result<(), ReplyError> {
    Err(Error::Internal("not built".into()).into())
}

/// List deliverables (not built yet; C16).
#[utoipa::path(
    get,
    path = "/api/deliverables",
    responses(
        (status = 500, description = "Not built yet", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn list() -> Result<(), ReplyError> {
    Err(Error::Internal("not built".into()).into())
}
