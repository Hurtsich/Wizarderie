//! The data of the lead's digest (plan §11.3). The function is in `lead`.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::model::{CardId, EventId, RunId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    RunFailed,
    ReworkCap,
    AwaitingValidation,
    MergeReturned,
    MergeStuck,
    WorktreeKept,
    RequestAsked,
    RequestAnswered,
    Proposal,
    NoReviewer,
    HarnessSuspended,
    SandboxUnavailable,
    RunUnsandboxed,
    SkillKept,
    Mentioned,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Notice {
    pub kind: NoticeKind,
    #[schema(value_type = Option<i64>)]
    pub card: Option<CardId>,
    #[schema(value_type = Option<i64>)]
    pub run: Option<RunId>,
    pub text: String,
    #[schema(value_type = i64)]
    pub event: EventId,
}
