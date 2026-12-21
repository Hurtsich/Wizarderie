//! What the server asks of the engine: the two are built apart and meet here (plan §3.2).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::Error;
use crate::model::{Actor, CardId, ProjectId, RunId, Timestamp};
use crate::setup::SetupState;
use crate::snapshot::{SandboxState, Snapshot, Suspension};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct HarnessInfo {
    pub id: String,
    pub available: bool,
    pub version: Option<String>,
    pub detail: String,
    pub needs_network: bool,
    pub suspension: Option<Suspension>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct EngineStatus {
    pub harnesses: Vec<HarnessInfo>,
    pub sandbox_backend: String,
    pub sandbox: SandboxState,
    pub running: u32,
}

/// How to start the lead's interactive session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LeadLaunch {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
    pub resumed: bool,
    /// The command is the installation's assistant, not the lead's session.
    pub assistant: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct DeliverRequest {
    #[schema(value_type = i64)]
    pub card: CardId,
    #[schema(value_type = Option<i64>)]
    pub run: Option<RunId>,
    pub source: String,
    pub domain: String,
    pub element: String,
    pub what: Option<String>,
    /// The token's actor, as the route resolved it.
    pub by: Actor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Deliverable {
    pub id: i64,
    #[schema(value_type = i64)]
    pub project_id: ProjectId,
    pub domain: String,
    pub element: String,
    pub file: String,
    #[schema(value_type = i64)]
    pub card_id: CardId,
    #[schema(value_type = Option<i64>)]
    pub run_id: Option<RunId>,
    pub what: Option<String>,
    pub delivered_by: String,
    #[schema(value_type = i64)]
    pub delivered_at: Timestamp,
    #[schema(value_type = Option<i64>)]
    pub replaced_at: Option<Timestamp>,
}

pub trait EnginePort: Send + Sync {
    fn poke(&self);
    fn snapshot(&self) -> Result<Snapshot, Error>;
    fn status(&self) -> EngineStatus;
    /// Forget what the probes of the harnesses answered, so the next `status` asks again: a login
    /// that just ran must not be read through an answer kept before it.
    fn reprobe(&self) {}
    fn branch_tip(&self, card: CardId) -> Result<Option<String>, Error>;
    /// The commit a live review run reads.
    fn reviewed_sha(&self, run: RunId) -> Result<Option<String>, Error>;
    fn stop_run(&self, run: RunId) -> Result<(), Error>;
    /// `true`: written on the session's input.
    fn message_run(&self, run: RunId, text: &str) -> Result<bool, Error>;
    fn run_log(&self, run: RunId, tail: usize) -> Result<Vec<String>, Error>;
    fn lead_launch(&self) -> Result<LeadLaunch, Error>;
    /// The state of the installation: runs each harness's own status command. Takes no actor, so
    /// the route judges first.
    fn setup(&self) -> Result<SetupState, Error>;
    fn deliver(&self, request: &DeliverRequest) -> Result<Deliverable, Error>;
}
