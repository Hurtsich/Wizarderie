//! Deliverables' files (plan §14). A stub until they are built.

use wzdr_core::error::Error;
use wzdr_core::model::Event;
use wzdr_core::ports::{DeliverRequest, Deliverable};

use crate::ctx::Ctx;

pub fn deliver(_ctx: &Ctx, _request: &DeliverRequest) -> Result<Deliverable, Error> {
    Err(Error::Internal("not built".to_owned()))
}

/// Called by the dispatcher's loop for every event of the journal.
pub fn on_event(_ctx: &Ctx, _event: &Event) {}
