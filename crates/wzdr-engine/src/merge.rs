//! The merge queue (plan §9.4). A stub until it is built: a merge ends at once, and says so.

use std::sync::Arc;

use wzdr_core::error::Error;
use wzdr_core::model::{CardId, EndCause, Usage};
use wzdr_store::{Claimed, RunEnding};

use crate::ctx::Ctx;

pub async fn run(ctx: Arc<Ctx>, claimed: Claimed) {
    let ending = RunEnding {
        cause: EndCause::Internal,
        note: Some("not built".to_owned()),
        reset_at: None,
        head_sha: None,
        usage: Usage::default(),
    };
    if let Err(error) = ctx.store.end_run(claimed.run.id, &ending, ctx.now()) {
        tracing::error!(run = claimed.run.id, "{error}");
    }
}

/// The cards whose interrupted merge this finished.
pub fn finish_interrupted(_ctx: &Ctx) -> Result<Vec<CardId>, Error> {
    Ok(Vec::new())
}
