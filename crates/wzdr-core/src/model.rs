//! Every type the parts of the board share (plan §6, §7).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::Error;

/// Unix milliseconds, UTC.
pub type Timestamp = i64;
pub type CardId = i64;
pub type RunId = i64;
pub type ProjectId = i64;
pub type RequestId = i64;
pub type CommentId = i64;
pub type EventId = i64;
pub type MentionId = i64;
pub type NoteId = i64;

/// The column of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Backlog,
    Todo,
    InProgress,
    Review,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Low,
    Medium,
    High,
    Urgent,
}

/// The verdict in force on a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    Approved,
    ChangesRequested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Approve,
    Changes,
}

/// What a role is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Duty {
    Work,
    Review,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Network {
    Host,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SandboxMode {
    Enforced,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Work,
    Review,
    Merge,
}

/// One of the three ends of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Succeeded,
    Failed,
    Stopped,
}

/// What the dispatcher does after a run depends on this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CauseClass {
    Ok,
    Machine,
    HarnessWide,
    Agent,
    Operator,
}

/// Why a run ended (plan §7.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EndCause {
    // succeeded
    Delivered,
    Asked,
    Merged,
    NothingToMerge,
    PullRequestOpened,
    // failed, harness-wide
    HarnessAuth,
    HarnessLimit,
    // failed, machine
    HarnessError,
    SandboxUnavailable,
    Workspace,
    Launch,
    Timeout,
    MainMoved,
    Internal,
    // failed, agent
    NoDelivery,
    Blocked,
    RebaseConflict,
    VerifyFailed,
    DirtyWorktree,
    ShaMismatch,
    PullRequestClosed,
    // stopped, operator
    ByHuman,
    Recalled,
    // stopped, machine, not counted
    ServerShutdown,
    Frozen,
    ForgeUnavailable,
}

impl EndCause {
    pub fn outcome(self) -> Outcome {
        use EndCause::*;
        match self {
            Delivered | Asked | Merged | NothingToMerge | PullRequestOpened => Outcome::Succeeded,
            HarnessAuth | HarnessLimit | HarnessError | SandboxUnavailable | Workspace | Launch
            | Timeout | MainMoved | Internal | NoDelivery | Blocked | RebaseConflict
            | VerifyFailed | DirtyWorktree | ShaMismatch | PullRequestClosed => Outcome::Failed,
            ByHuman | Recalled | ServerShutdown | Frozen | ForgeUnavailable => Outcome::Stopped,
        }
    }

    pub fn class(self) -> CauseClass {
        use EndCause::*;
        match self {
            Delivered | Asked | Merged | NothingToMerge | PullRequestOpened => CauseClass::Ok,
            HarnessAuth | HarnessLimit => CauseClass::HarnessWide,
            HarnessError | SandboxUnavailable | Workspace | Launch | Timeout | MainMoved
            | Internal | ServerShutdown | Frozen | ForgeUnavailable => CauseClass::Machine,
            NoDelivery | Blocked | RebaseConflict | VerifyFailed | DirtyWorktree | ShaMismatch
            | PullRequestClosed => CauseClass::Agent,
            ByHuman | Recalled => CauseClass::Operator,
        }
    }

    /// Whether the run is charged to the card: an outage of the provider, of the forge or
    /// of the server is not, nor a freeze that ended it.
    pub fn counted(self) -> bool {
        use EndCause::*;
        !matches!(self, HarnessAuth | HarnessLimit | ServerShutdown | Frozen | ForgeUnavailable)
    }
}

/// A card an agent proposed, and what became of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Proposal {
    Open,
    Accepted,
    Dismissed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RequestKind {
    Decision,
    Trial,
    Validation,
}

/// Whether a review must come from another harness (plan §7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CrossHarness {
    Off,
    Prefer,
    Require,
}

/// Who acts. The server derives it from the token (plan §7.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Actor {
    Human,
    Lead,
    System,
    Agent {
        role: String,
        instance: u32,
        #[schema(value_type = i64)]
        run: RunId,
        #[schema(value_type = i64)]
        card: CardId,
        kind: RunKind,
        harness: String,
    },
}

impl Actor {
    /// The name written beside what the actor did: `user`, `lead`, `system` or `<role>-<instance>`.
    pub fn label(&self) -> String {
        match self {
            Actor::Human => "user".into(),
            Actor::Lead => "lead".into(),
            Actor::System => "system".into(),
            Actor::Agent { role, instance, .. } => format!("{role}-{instance}"),
        }
    }
}

/// Where a project stands. It starts and stops nothing: the dispatcher never reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Scoping,
    Active,
    Done,
}

impl ProjectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ProjectStatus::Scoping => "scoping",
            ProjectStatus::Active => "active",
            ProjectStatus::Done => "done",
        }
    }

    pub fn parse(text: &str) -> Option<ProjectStatus> {
        match text {
            "scoping" => Some(ProjectStatus::Scoping),
            "active" => Some(ProjectStatus::Active),
            "done" => Some(ProjectStatus::Done),
            _ => None,
        }
    }
}

/// How a project's validated cards reach its main branch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MergeMode {
    /// The merge queue advances the main branch of the repository.
    #[default]
    Local,
    /// The merge queue opens a pull request on the forge of the remote `origin`.
    PullRequest,
}

impl MergeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            MergeMode::Local => "local",
            MergeMode::PullRequest => "pull_request",
        }
    }

    pub fn parse(text: &str) -> Option<MergeMode> {
        match text {
            "local" => Some(MergeMode::Local),
            "pull_request" => Some(MergeMode::PullRequest),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Project {
    #[schema(value_type = i64)]
    pub id: ProjectId,
    pub slug: String,
    pub name: String,
    pub repo: String,
    pub main_branch: String,
    pub verify_cmd: Option<String>,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
    #[schema(value_type = Option<i64>)]
    pub archived_at: Option<Timestamp>,
    /// One line, shown on the project's lane.
    pub description: String,
    pub status: ProjectStatus,
    /// The current version of the specification, 0 for none.
    pub spec_version: u32,
    /// Slugs of the projects this one builds on.
    pub builds_on: Vec<String>,
    /// Slugs of the projects that build on this one: never stored, filled at each read.
    pub used_by: Vec<String>,
    pub merge_mode: MergeMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NewProject {
    pub slug: String,
    pub name: String,
    pub repo: String,
    pub main_branch: Option<String>,
    pub verify_cmd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ProjectPatch {
    pub name: Option<String>,
    pub main_branch: Option<String>,
    /// `Some("")` clears it.
    pub verify_cmd: Option<String>,
    pub description: Option<String>,
    pub status: Option<ProjectStatus>,
    pub merge_mode: Option<MergeMode>,
}

/// A repository more of a project: what a card on it opens, in place of the project's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Repository {
    pub name: String,
    pub path: String,
    pub main_branch: String,
    pub verify_cmd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NewRepository {
    pub path: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub main_branch: Option<String>,
    #[serde(default)]
    pub verify_cmd: Option<String>,
}

/// `Some("")` clears the command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RepositoryPatch {
    #[serde(default)]
    pub main_branch: Option<String>,
    #[serde(default)]
    pub verify_cmd: Option<String>,
}

/// One version of a project's specification, whole. Version 0 is « none yet »: empty, no author.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Spec {
    pub project: String,
    pub version: u32,
    pub text: String,
    pub note: String,
    pub author: String,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
}

/// A version in the history: never its text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SpecVersion {
    pub version: u32,
    pub note: String,
    pub author: String,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
}

/// A specification saved from the version it was written from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NewSpec {
    pub text: String,
    pub base_version: u32,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Role {
    pub name: String,
    pub duty: Duty,
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub prompt: String,
    pub skills: Vec<String>,
    pub max_instances: u32,
    pub network: Network,
    pub sandbox: SandboxMode,
    pub builtin: bool,
    pub active: bool,
}

/// Why a card does not move, and what lifts it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Freeze {
    pub by: String,
    pub reason: String,
    #[schema(value_type = i64)]
    pub since: Timestamp,
    #[schema(value_type = Vec<i64>)]
    pub until_cards: Vec<CardId>,
    #[schema(value_type = Option<i64>)]
    pub until_request: Option<RequestId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NewFreeze {
    pub reason: String,
    #[schema(value_type = Vec<i64>)]
    pub until_cards: Vec<CardId>,
    #[schema(value_type = Option<i64>)]
    pub until_request: Option<RequestId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Card {
    #[schema(value_type = i64)]
    pub id: CardId,
    #[schema(value_type = i64)]
    pub project_id: ProjectId,
    #[schema(value_type = Option<i64>)]
    pub parent_id: Option<CardId>,
    pub title: String,
    pub description: String,
    pub status: Status,
    pub position: f64,
    pub priority: Priority,
    pub assignee: Option<String>,
    pub reviewer: Option<String>,
    pub review_state: Option<ReviewState>,
    pub reviewed_by: Option<String>,
    pub reviewed_harness: Option<String>,
    pub approved_sha: Option<String>,
    pub validated_by: Option<String>,
    #[schema(value_type = Option<i64>)]
    pub validated_at: Option<Timestamp>,
    pub validated_sha: Option<String>,
    pub delegated: bool,
    pub returned_cause: Option<EndCause>,
    pub frozen: Option<Freeze>,
    pub proposal: Option<Proposal>,
    /// The card that asked this one as a gesture.
    #[schema(value_type = Option<i64>)]
    pub gesture_for: Option<CardId>,
    pub entry_seq: i64,
    #[schema(value_type = i64)]
    pub entered_at: Timestamp,
    pub rework_rounds: u32,
    pub merged_sha: Option<String>,
    #[schema(value_type = Option<i64>)]
    pub merged_at: Option<Timestamp>,
    pub created_by: String,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
    #[schema(value_type = i64)]
    pub updated_at: Timestamp,
    #[schema(value_type = Option<i64>)]
    pub archived_at: Option<Timestamp>,
    /// A repository more of its project, by name; `None`: the project's own.
    pub repo: Option<String>,
    /// The address of the pull request the card waits for, or was merged by.
    pub pull_request: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NewCard {
    pub project: String,
    pub title: String,
    pub description: String,
    pub status: Option<Status>,
    pub priority: Option<Priority>,
    pub assignee: Option<String>,
    pub reviewer: Option<String>,
    #[schema(value_type = Option<i64>)]
    pub parent_id: Option<CardId>,
    pub proposal: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CardPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub priority: Option<Priority>,
    /// `Some("")` clears it.
    pub assignee: Option<String>,
    /// `Some("")` clears it.
    pub reviewer: Option<String>,
    /// `Some(0)` clears it.
    #[schema(value_type = Option<i64>)]
    pub parent_id: Option<CardId>,
    /// `Some("")`: the project's own.
    pub repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Comment {
    #[schema(value_type = i64)]
    pub id: CommentId,
    #[schema(value_type = i64)]
    pub card_id: CardId,
    pub author: String,
    #[schema(value_type = Option<i64>)]
    pub run_id: Option<RunId>,
    pub body: String,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
}

/// One option of a decision (plan §7.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Choice {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub implies: String,
    #[serde(default)]
    pub pros: Vec<String>,
    #[serde(default)]
    pub cons: Vec<String>,
    #[serde(default)]
    pub recommended: bool,
}

/// What a field of a form takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldKind {
    Text,
    Long,
    Number { unit: Option<String> },
    Check,
    Choice { options: Vec<String> },
}

/// A field the user fills.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Field {
    pub id: String,
    pub label: String,
    pub kind: FieldKind,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Link {
    pub text: String,
    pub url: String,
}

/// What a request shows and asks beyond its question (plan §7.1): every member may be left out.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ToSchema)]
pub struct RequestForm {
    #[serde(default)]
    pub context: String,
    #[serde(default)]
    pub options: Vec<Choice>,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub criteria: Vec<String>,
    #[serde(default)]
    pub fields: Vec<Field>,
    #[serde(default)]
    pub links: Vec<Link>,
}

/// The value of a field: a tick, a number or a text — in that order, for serde's sake (measure N3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum FieldValue {
    Check(bool),
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct RequestAnswer {
    pub choice: Option<String>,
    #[serde(default)]
    pub values: std::collections::BTreeMap<String, FieldValue>,
    pub text: Option<String>,
}

/// What somebody waits for from the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Request {
    #[schema(value_type = i64)]
    pub id: RequestId,
    #[schema(value_type = i64)]
    pub card_id: CardId,
    pub kind: RequestKind,
    pub text: String,
    pub form: RequestForm,
    pub asked_by: String,
    #[schema(value_type = Option<i64>)]
    pub run_id: Option<RunId>,
    #[schema(value_type = i64)]
    pub asked_at: Timestamp,
    pub answer: Option<RequestAnswer>,
    pub answered_by: Option<String>,
    #[schema(value_type = Option<i64>)]
    pub answered_at: Option<Timestamp>,
    #[schema(value_type = Option<i64>)]
    pub withdrawn_at: Option<Timestamp>,
    pub applied_by: Option<String>,
    #[schema(value_type = Option<i64>)]
    pub applied_at: Option<Timestamp>,
    pub applied_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NewRequest {
    pub kind: RequestKind,
    pub text: String,
    #[serde(default)]
    pub form: RequestForm,
    #[serde(default)]
    pub freeze: bool,
}

/// What only a human can do, asked as a card assigned to the user (plan §8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct NewGesture {
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub freeze: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ToSchema)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cost_usd: Option<f64>,
}

/// The project's check that failed a merge, as facts: the command the project asked for, the code it
/// ended with, and the end of what it said — the whole of it when it said nothing. The run's `note`
/// holds the same as lines an agent reads; this is the same as data, for a page that speaks another
/// language (GC9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct VerifyFacts {
    pub command: String,
    /// None when a signal killed the command: there is no code to say then.
    pub exit_code: Option<i32>,
    /// The end of the command's output, empty when it said nothing.
    pub output: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Run {
    #[schema(value_type = i64)]
    pub id: RunId,
    #[schema(value_type = i64)]
    pub card_id: CardId,
    pub kind: RunKind,
    pub role: Option<String>,
    pub instance: Option<u32>,
    pub harness: Option<String>,
    pub entry_seq: i64,
    pub session: Option<String>,
    #[schema(value_type = Option<i64>)]
    pub resumed_from: Option<RunId>,
    pub sandboxed: bool,
    pub trial: bool,
    #[schema(value_type = i64)]
    pub started_at: Timestamp,
    #[schema(value_type = Option<i64>)]
    pub ended_at: Option<Timestamp>,
    pub outcome: Option<Outcome>,
    pub cause: Option<EndCause>,
    pub note: Option<String>,
    /// The check that failed this run, when one did; `None` for every other end.
    pub verify: Option<VerifyFacts>,
    #[schema(value_type = Option<i64>)]
    pub reset_at: Option<Timestamp>,
    pub head_sha: Option<String>,
    pub usage: Usage,
}

/// One line of the journal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Event {
    #[schema(value_type = i64)]
    pub id: EventId,
    #[schema(value_type = i64)]
    pub at: Timestamp,
    pub actor: String,
    #[schema(value_type = Option<i64>)]
    pub run_id: Option<RunId>,
    pub kind: String,
    #[schema(value_type = Option<i64>)]
    pub project_id: Option<ProjectId>,
    #[schema(value_type = Option<i64>)]
    pub card_id: Option<CardId>,
    #[schema(value_type = Object)]
    pub data: serde_json::Value,
}

/// A comment that names the user, until the user has read it (plan §9.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Mention {
    #[schema(value_type = i64)]
    pub id: MentionId,
    #[schema(value_type = i64)]
    pub comment_id: CommentId,
    #[schema(value_type = i64)]
    pub card_id: CardId,
    pub author: String,
    /// The first 200 characters of the comment.
    pub excerpt: String,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
}

/// A line of the user's notepad (plan §10.2). Its text is in no event (GC18).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Note {
    #[schema(value_type = i64)]
    pub id: NoteId,
    pub text: String,
    pub created_by: String,
    #[schema(value_type = i64)]
    pub created_at: Timestamp,
    /// The card it became.
    #[schema(value_type = Option<i64>)]
    pub card_id: Option<CardId>,
    /// When it became a card or was discarded; none: open.
    #[schema(value_type = Option<i64>)]
    pub closed_at: Option<Timestamp>,
}

/// What the board does, changeable at run time (plan §5, §6.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Settings {
    pub delegation: bool,
    pub cross_harness: CrossHarness,
    pub max_runs: u32,
    pub paused: bool,
    pub run_max_secs: u64,
    pub verify_max_secs: u64,
    pub keep_days: u32,
    pub lead_project: Option<String>,
    /// The language the user picked for the page, `en` or `fr`; none: the system's.
    pub ui_language: Option<String>,
    /// The theme the user picked, `auto`, `light` or `dark`; none: `auto`.
    pub ui_theme: Option<String>,
    /// `<latitude>,<longitude>` in degrees, north and east positive; none: no place is assumed.
    pub ui_location: Option<String>,
}

/// The values of a board nobody has configured.
impl Default for Settings {
    fn default() -> Self {
        Settings {
            delegation: true,
            cross_harness: CrossHarness::Prefer,
            max_runs: 3,
            paused: false,
            run_max_secs: 10_800,
            verify_max_secs: 3_600,
            keep_days: 30,
            lead_project: None,
            ui_language: None,
            ui_theme: None,
            ui_location: None,
        }
    }
}

impl Settings {
    pub const KEYS: &'static [&'static str] = &[
        "delegation",
        "review.cross_harness",
        "dispatcher.max_runs",
        "dispatcher.paused",
        "run.max_secs",
        "merge.verify_max_secs",
        "runs.keep_days",
        "lead.project",
        "ui.language",
        "ui.theme",
        "ui.location",
    ];

    /// The settings from the rows of the table; a key without a row keeps its default.
    pub fn from_pairs(pairs: &[(String, String)]) -> Result<Settings, Error> {
        let mut settings = Settings::default();
        for (key, value) in pairs {
            settings.apply(key, value)?;
        }
        Ok(settings)
    }

    pub fn check_value(key: &str, value: &str) -> Result<(), Error> {
        Settings::default().apply(key, value)
    }

    fn apply(&mut self, key: &str, value: &str) -> Result<(), Error> {
        match key {
            "delegation" => self.delegation = switch(key, value)?,
            "review.cross_harness" => {
                self.cross_harness = match value {
                    "off" => CrossHarness::Off,
                    "prefer" => CrossHarness::Prefer,
                    "require" => CrossHarness::Require,
                    _ => return Err(bad_value(key, value, "`off`, `prefer` or `require`")),
                }
            }
            "dispatcher.max_runs" => self.max_runs = count(key, value)?,
            "dispatcher.paused" => self.paused = switch(key, value)?,
            "run.max_secs" => self.run_max_secs = count(key, value)?,
            "merge.verify_max_secs" => self.verify_max_secs = count(key, value)?,
            "runs.keep_days" => self.keep_days = count(key, value)?,
            // Empty: the first project.
            "lead.project" => {
                self.lead_project = (!value.is_empty()).then(|| value.to_owned());
            }
            // Empty: the system's language.
            "ui.language" => {
                self.ui_language = match value {
                    "" => None,
                    "en" | "fr" => Some(value.to_owned()),
                    _ => return Err(bad_value(key, value, "`en`, `fr` or nothing")),
                }
            }
            // Empty: `auto`.
            "ui.theme" => {
                self.ui_theme = match value {
                    "" => None,
                    "auto" | "light" | "dark" => Some(value.to_owned()),
                    _ => return Err(bad_value(key, value, "`auto`, `light`, `dark` or nothing")),
                }
            }
            // Empty: no place.
            "ui.location" => {
                self.ui_location = match value {
                    "" => None,
                    _ if location(value) => Some(value.to_owned()),
                    _ => {
                        return Err(bad_value(
                            key,
                            value,
                            "`<latitude>,<longitude>` in degrees (−90 to 90, −180 to 180) or nothing",
                        ));
                    }
                }
            }
            _ => {
                return Err(Error::Invalid(format!(
                    "unknown setting `{key}`: use one of {}",
                    Settings::KEYS.join(", ")
                )));
            }
        }
        Ok(())
    }
}

/// `<latitude>,<longitude>`: two decimal numbers, the first within ±90, the second within ±180.
fn location(value: &str) -> bool {
    let number = |text: &str, limit: f64| {
        let text = text.trim();
        let plain = text.strip_prefix(['-', '+']).unwrap_or(text);
        !plain.is_empty()
            && plain.chars().all(|c| c.is_ascii_digit() || c == '.')
            && plain.chars().filter(|c| *c == '.').count() <= 1
            && plain != "."
            && text.parse::<f64>().is_ok_and(|n| n.abs() <= limit)
    };
    match value.split_once(',') {
        Some((lat, lon)) => number(lat, 90.0) && number(lon, 180.0),
        None => false,
    }
}

fn bad_value(key: &str, value: &str, expected: &str) -> Error {
    Error::Invalid(format!("`{value}` is not a value of `{key}`: give {expected}"))
}

fn switch(key: &str, value: &str) -> Result<bool, Error> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(bad_value(key, value, "`on` or `off`")),
    }
}

fn count<T: std::str::FromStr + PartialOrd + From<u8>>(key: &str, value: &str) -> Result<T, Error> {
    value
        .parse::<T>()
        .ok()
        .filter(|n| *n >= T::from(1))
        .ok_or_else(|| bad_value(key, value, "a whole number, at least 1"))
}
