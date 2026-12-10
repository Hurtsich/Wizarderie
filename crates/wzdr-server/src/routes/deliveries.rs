//! Deliverable routes (plan §14).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, CardId};
use wzdr_core::ports::{DeliverRequest, Deliverable};

use crate::auth::CurrentActor;
use crate::reply::{ApiJson, ApiPath, ApiQuery, ReplyError};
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
    let listed = state.store(move |s| s.deliverables(&project, current_only)).await?;
    Ok(Json(listed))
}
