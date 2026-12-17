//! The state of the installation (plan I3 §12.1).

use axum::Json;
use axum::extract::State;
use wzdr_core::error::Error;
use wzdr_core::model::Actor;
use wzdr_core::setup::SetupState;

use crate::auth::CurrentActor;
use crate::reply::ReplyError;
use crate::state::ServerState;

/// The six steps of an installation, each done or not (the user, the lead). Reading it runs each
/// harness's own status command: the actor is judged before the engine is asked.
#[utoipa::path(
    get,
    path = "/api/setup",
    responses(
        (status = 200, description = "The state of the installation", body = SetupState),
        (status = 401, description = "Unauthorized", body = crate::reply::ErrorBody),
        (status = 403, description = "Forbidden", body = crate::reply::ErrorBody),
    )
)]
pub(crate) async fn state(
    State(state): State<ServerState>,
    CurrentActor(actor): CurrentActor,
) -> Result<Json<SetupState>, ReplyError> {
    if !matches!(actor, Actor::Human | Actor::Lead) {
        return Err(Error::Forbidden("only the user or the lead may read this".into()).into());
    }
    Ok(Json(state.engine(|e| e.setup()).await?))
}
