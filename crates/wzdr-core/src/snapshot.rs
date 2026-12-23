//! The data the dispatcher's decision reads and gives (plan §8). The functions are in `dispatch`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::model::{Card, CardId, EndCause, RequestId, Role, RunId, RunKind, Settings, Timestamp};
use crate::ports::HarnessReason;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RunBrief {
    #[schema(value_type = i64)]
    pub id: RunId,
    #[schema(value_type = i64)]
    pub card: CardId,
    pub kind: RunKind,
    pub role: Option<String>,
    pub instance: Option<u32>,
    pub harness: Option<String>,
    pub entry_seq: i64,
    pub session: Option<String>,
    #[schema(value_type = i64)]
    pub started_at: Timestamp,
    #[schema(value_type = Option<i64>)]
    pub ended_at: Option<Timestamp>,
    pub cause: Option<EndCause>,
    #[schema(value_type = Option<i64>)]
    pub reset_at: Option<Timestamp>,
    pub trial: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CardFacts {
    pub card: Card,
    /// This card's, newest first.
    pub runs: Vec<RunBrief>,
    #[schema(value_type = Option<i64>)]
    pub open_request: Option<RequestId>,
    pub branch_ahead: Option<u32>,
    pub author_harness: Option<String>,
    pub project_problem: Option<String>,
    /// What the last read of the card's pull request found in the way; kept in memory alone.
    pub pull_request_detail: Option<String>,
    /// The typed reason of `pull_request_detail`, for the page to word in its own language.
    #[serde(default)]
    pub pull_request_reason: Option<PullRequestReason>,
}

/// What is in the way of a card waiting for its pull request, as a code a page can put in its own
/// language. A newer engine's unknown code falls back to `detail`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum PullRequestReason {
    /// The pull request is in conflict with the main branch.
    Conflict,
    /// The forge's program did not answer after repeated reads.
    ForgeUnreachable { detail: String },
    /// The forge's program could not be found or is too old.
    ForgeUnavailable { detail: String },
    /// Merged on the forge, but uncommitted files block the local main branch.
    MainDirty { files: Vec<String> },
    /// Merged on the forge, but the local main branch holds commits the remote lacks.
    MainMoved { remote: String },
    /// Merged on the forge, but the local main branch could not follow for another reason.
    MainCannotFollow { detail: String },
    /// Merged into `base`, and the main branch does not hold the commit.
    CommitMissing { base: String },
    /// The card has no merge run.
    NoMergeRun,
    /// Another error without a dedicated code.
    Other { detail: String },
}

impl PullRequestReason {
    /// The English sentence of this reason, for the command line and as a fallback.
    pub fn sentence(&self) -> String {
        let cannot = "it is merged, and the local main branch cannot follow";
        match self {
            PullRequestReason::Conflict => {
                "it is in conflict with the main branch: resolve it on the forge, or close it"
                    .to_owned()
            }
            PullRequestReason::ForgeUnreachable { detail } => {
                format!("the forge does not answer: {detail}")
            }
            PullRequestReason::ForgeUnavailable { detail } => detail.clone(),
            PullRequestReason::MainDirty { files } => {
                format!("{cannot}: files in the way: {}", files.join(", "))
            }
            PullRequestReason::MainMoved { remote } => {
                format!("{cannot}: it holds commits that `{remote}` lacks")
            }
            PullRequestReason::MainCannotFollow { detail } => format!("{cannot}: {detail}"),
            PullRequestReason::CommitMissing { base } => {
                format!("it was merged into `{base}`, and the main branch does not hold the commit")
            }
            PullRequestReason::NoMergeRun => "the card has no merge run".to_owned(),
            PullRequestReason::Other { detail } => detail.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct HarnessState {
    pub id: String,
    pub available: bool,
    pub detail: String,
    pub reason: Option<HarnessReason>,
    pub needs_network: bool,
    /// Its last 20 ended runs, newest first.
    pub recent: Vec<RunBrief>,
    #[schema(value_type = Option<i64>)]
    pub resumed_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SandboxState {
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Snapshot {
    #[schema(value_type = i64)]
    pub now: Timestamp,
    pub settings: Settings,
    pub roles: Vec<Role>,
    pub cards: Vec<CardFacts>,
    pub active: Vec<RunBrief>,
    pub harnesses: Vec<HarnessState>,
    pub sandbox: SandboxState,
}

/// A run the dispatcher wants claimed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Launch {
    #[schema(value_type = i64)]
    pub card: CardId,
    pub kind: RunKind,
    pub role: Option<String>,
    pub instance: Option<u32>,
    pub harness: Option<String>,
    pub entry_seq: i64,
    #[schema(value_type = Option<i64>)]
    pub resumed_from: Option<RunId>,
    pub session: Option<String>,
    pub sandboxed: bool,
    pub trial: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Suspension {
    pub cause: EndCause,
    #[schema(value_type = i64)]
    pub since: Timestamp,
    pub losses: u32,
    #[schema(value_type = i64)]
    pub next_trial_at: Timestamp,
}

/// The one reason of a card: why it starts, or why it does not (plan §8.6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Why {
    WillLaunch {
        kind: RunKind,
        role: Option<String>,
        instance: Option<u32>,
    },
    Backlog,
    Proposal,
    Paused,
    Merged {
        sha: String,
    },
    NothingToMerge,
    Frozen {
        by: String,
        reason: String,
        #[schema(value_type = Vec<i64>)]
        until_cards: Vec<CardId>,
        #[schema(value_type = Option<i64>)]
        until_request: Option<RequestId>,
    },
    Running {
        #[schema(value_type = i64)]
        run: RunId,
        kind: RunKind,
        who: String,
        #[schema(value_type = i64)]
        since: Timestamp,
    },
    AwaitingAnswer {
        #[schema(value_type = i64)]
        request: RequestId,
    },
    NoAssignee,
    AssigneeActs {
        who: String,
    },
    RoleUnknown {
        role: String,
    },
    RoleInactive {
        role: String,
    },
    NoReviewer,
    NoIndependentReviewer {
        author_harness: String,
    },
    ReviewerActs {
        who: String,
    },
    HarnessUnavailable {
        harness: String,
        reason: Option<HarnessReason>,
        detail: String,
    },
    HarnessSuspended {
        harness: String,
        cause: EndCause,
        #[schema(value_type = i64)]
        since: Timestamp,
        #[schema(value_type = i64)]
        next_trial_at: Timestamp,
    },
    SandboxUnavailable {
        detail: String,
    },
    NetworkRule {
        role: String,
        harness: String,
    },
    RoleAtCap {
        role: String,
        cap: u32,
    },
    BoardAtCap {
        cap: u32,
        #[schema(value_type = Vec<i64>)]
        ahead: Vec<CardId>,
    },
    RetryScheduled {
        #[schema(value_type = i64)]
        at: Timestamp,
        after: EndCause,
    },
    AlreadyRan {
        #[schema(value_type = i64)]
        run: RunId,
        cause: EndCause,
    },
    ReworkCapReached {
        rounds: u32,
    },
    AwaitingValidation {
        approved_by: String,
        delegation: bool,
    },
    MergeQueued {
        #[schema(value_type = i64)]
        behind: CardId,
    },
    ProjectNotReady {
        detail: String,
    },
    AwaitingPullRequest {
        url: String,
        detail: Option<String>,
        #[serde(default)]
        reason: Option<PullRequestReason>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Plan {
    pub launches: Vec<Launch>,
    pub why: BTreeMap<CardId, Why>,
}
