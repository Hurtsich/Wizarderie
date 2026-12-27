//! What the server asks of the engine: the two are built apart and meet here (plan §3.2).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::changes::{CardChanges, FileLines};
use crate::config::Config;
use crate::error::Error;
use crate::model::{Actor, CardId, ProjectId, RunId, Timestamp};
use crate::ops::{DiagFacts, HarnessCaps};
use crate::setup::SetupState;
use crate::snapshot::{SandboxState, Snapshot, Suspension};
use crate::transcript::{Activity, Transcript};

/// Why a harness cannot run an agent, as a code a page can put in its own language. A cause with
/// no code (a failed installation of a plug-in) has the probe's words only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum HarnessReason {
    NotInstalled,
    /// The program is there and does not say its version.
    NoVersion,
    TooOld {
        needs: String,
    },
    /// No login of the harness for the tool's agents.
    NotSignedIn,
    /// The sign-in could not be checked, or there is none.
    SignInUnverified,
    /// The harness's home for the tool lacks the settings a run needs.
    NotConfigured,
}

impl HarnessReason {
    /// Whether `wzdr harness login <id>` is what settles it.
    pub fn login_settles(&self) -> bool {
        matches!(
            self,
            HarnessReason::NotSignedIn
                | HarnessReason::SignInUnverified
                | HarnessReason::NotConfigured
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct HarnessInfo {
    pub id: String,
    pub available: bool,
    pub version: Option<String>,
    pub detail: String,
    pub reason: Option<HarnessReason>,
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
    /// Where the file is on this machine; absent when it cannot be opened (gone, or a link that
    /// leads out of the project's deliverables). Filled by the listing.
    pub path: Option<String>,
    /// Opening it downloads it: its kind is not one a tab shows.
    pub download: bool,
}

/// A delivered file, open.
#[derive(Debug)]
pub struct DeliverableFile {
    pub name: String,
    pub file: std::fs::File,
    pub size: u64,
}

/// What became of a message sent to a run (plan I4 §9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// The session reads its input: the line was written and acknowledged.
    Written,
    /// Not yet known taken: the line is in the run's inbox, or its write on the input of a session
    /// that does not read is begun and not finished.
    Queued,
    /// No live session, a merge, a harness with no transport, a write that failed, or a line the
    /// session did not take in time and that is never written.
    None,
}

/// `config.toml` as the server read it at its start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ConfigView {
    pub path: String,
    pub config: Config,
    /// The file on disk no longer says what the server read: only a restart takes it.
    pub changed: bool,
    /// Why the file on disk cannot be read, when it cannot: a start would fail on it.
    pub error: Option<String>,
}

pub trait EnginePort: Send + Sync {
    fn poke(&self);
    fn snapshot(&self) -> Result<Snapshot, Error>;
    fn status(&self) -> EngineStatus;
    /// Forget what the probes of the harnesses answered, so the next `status` asks again: a login
    /// that just ran must not be read through an answer kept before it.
    fn reprobe(&self) {}
    fn branch_tip(&self, card: CardId) -> Result<Option<String>, Error>;
    /// What the card's worktree holds uncommitted, one line of `git status` each, for the work run
    /// `run` that hands the card over. Empty too when it cannot be told: the merge asks again.
    fn uncommitted(&self, card: CardId, run: RunId) -> Result<Vec<String>, Error>;
    /// The commit a live review run reads.
    fn reviewed_sha(&self, run: RunId) -> Result<Option<String>, Error>;
    fn stop_run(&self, run: RunId) -> Result<(), Error>;
    /// What became of the message: written on the session's input, queued in its inbox, or neither.
    fn message_run(&self, run: RunId, text: &str) -> Result<Delivery, Error>;
    fn run_log(&self, run: RunId, tail: usize) -> Result<Vec<String>, Error>;
    /// The run's log as a thread anybody can read, whatever its harness.
    fn run_transcript(&self, run: RunId) -> Result<Transcript, Error>;
    /// What each active run is doing.
    fn activity(&self) -> Vec<Activity>;
    /// What the card's branch changes, or what the main branch took of it. Takes no actor: the route
    /// judges first, here and below.
    fn card_changes(&self, card: CardId) -> Result<CardChanges, Error>;
    /// The lines one file of these changes. `from` is the name it had, for a file renamed.
    fn card_file_lines(
        &self,
        card: CardId,
        path: &str,
        from: Option<&str>,
    ) -> Result<FileLines, Error>;
    fn lead_launch(&self) -> Result<LeadLaunch, Error>;
    /// The state of the installation: runs each harness's own status command. Takes no actor, so
    /// the route judges first.
    fn setup(&self) -> Result<SetupState, Error>;
    fn deliver(&self, request: &DeliverRequest) -> Result<Deliverable, Error>;
    /// The same rows, with where each file is and how it opens.
    fn locate_deliverables(&self, rows: Vec<Deliverable>) -> Result<Vec<Deliverable>, Error>;
    /// The file of one row of the record, open. `NotFound` when the record has no such row, or its
    /// file is not a regular file inside the project's deliverables.
    fn deliverable_file(&self, id: i64) -> Result<DeliverableFile, Error>;
    /// What each adapter declares. Runs nothing.
    fn harness_caps(&self) -> Vec<HarnessCaps>;
    /// What the diagnostic looks at: opens each repository, asks git its version. Takes no actor:
    /// the route judges first.
    fn diag_facts(&self, lead_present: bool, lead_armed: bool) -> Result<DiagFacts, Error>;
    /// `config.toml` as the server read it at its start.
    fn config(&self) -> ConfigView;
}
