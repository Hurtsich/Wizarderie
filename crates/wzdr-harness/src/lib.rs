//! One adapter per harness, and the fake one of the tests (plan §10).
//!
//! An adapter does not spawn processes or create sandboxes: it describes **how to start** a
//! harness and **how to read** its output, while the engine's supervisor owns processes, pipes,
//! sandboxing, and run termination.

pub mod agy;
pub mod claude;
pub mod fake;
pub mod hermes;
pub mod steer;

use std::path::PathBuf;

use wzdr_core::model::{CardId, RunId, RunKind, Timestamp, Usage};
use wzdr_core::ops::QuotaReading;
use wzdr_core::ports::HarnessReason;
use wzdr_core::transcript::Step;
use wzdr_sandbox::SandboxNeeds;

/// Host paths and configuration overrides passed to a harness adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostEnv {
    /// `WZDR_HOME`.
    pub home: PathBuf,
    /// The running `wzdr` binary.
    pub self_exe: PathBuf,
    /// Directories to search for a harness's program.
    pub path: Vec<PathBuf>,
    pub program_override: Option<String>,
    pub auth_mode: Option<String>,
}

/// Availability and version reported by [`Harness::probe`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub available: bool,
    pub version: Option<String>,
    pub detail: String,
    /// The code of an unavailability, when it has one.
    pub reason: Option<HarnessReason>,
}

/// How messages reach an already-running agent session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Steer {
    None,
    Stdin,
    InboxFile,
}

/// What a harness supports; the engine degrades gracefully when a capability is absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capabilities {
    pub steer: Steer,
    pub resume: bool,
    pub usage: bool,
    pub needs_network: bool,
}

/// Role metadata supplied to [`Harness::launch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleSpec {
    pub name: String,
    pub instance: u32,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub prompt: String,
}

/// Everything an adapter needs to prepare and launch a headless run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunContext {
    pub run: RunId,
    pub card: CardId,
    pub kind: RunKind,
    pub role: RoleSpec,
    pub workdir: PathBuf,
    pub run_dir: PathBuf,
    pub context_dir: PathBuf,
    pub first_message: String,
    pub resume: Option<String>,
    pub sandboxed: bool,
    pub env: Vec<(String, String)>,
}

/// Command specification returned by [`Harness::launch`] or [`Harness::login`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Written first on stdin; the pipe then stays open for follow-up messages.
    pub stdin: Vec<u8>,
}

/// Adapter-maintained state over the lifetime of one spawned process.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParseState {
    pub session: Option<String>,
    pub usage: Usage,
    pub last_error: Option<SessionError>,
    pub limit_reset_at: Option<Timestamp>,
    pub turns: u32,
    pub scratch: serde_json::Value,
    /// The engine's clock at the line being parsed, for a harness that says « in 38 minutes ».
    pub now: Timestamp,
    /// What the session had cost before this process, for a harness whose total is the session's.
    pub cost_before: Option<f64>,
}

impl ParseState {
    pub fn new() -> ParseState {
        ParseState::default()
    }
}

/// Error reported on a harness's event stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    Auth(String),
    Limit(String),
    Api(String),
}

/// Normalized event emitted by [`Harness::parse`].
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    Started {
        session: String,
    },
    /// What the agent says, calls or is answered: the readable log and the live line.
    Step(Step),
    TurnEnded {
        ok: bool,
    },
    Usage(Usage),
    RateLimit {
        status: String,
        reset_at: Option<Timestamp>,
    },
    Quota(QuotaReading),
    Error(SessionError),
}

/// Process exit status passed to [`Harness::end`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitInfo {
    pub code: Option<i32>,
    pub signal: Option<i32>,
}

/// Classification of how a harness process ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEnd {
    Completed,
    AuthFailed {
        detail: String,
    },
    UsageLimit {
        reset_at: Option<Timestamp>,
        detail: String,
    },
    ApiError {
        detail: String,
    },
    /// A tool the session needed was refused, with nobody there to grant it: the agent's or the
    /// card's trouble, not the machine's. `tool` names every refused one.
    Blocked {
        tool: String,
        reason: String,
    },
    Crashed {
        detail: String,
    },
}

/// Inputs for starting or resuming the lead's interactive session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadContext {
    pub home: PathBuf,
    pub cwd: PathBuf,
    pub prompt: String,
    pub resume: Option<String>,
    pub env: Vec<(String, String)>,
    pub hook_command: String,
}

/// Command and supporting files for the lead's interactive terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub files: Vec<(PathBuf, String)>,
    pub resumed: bool,
}

/// Failure while preparing or building a harness command.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HarnessError {
    #[error("{0}")]
    NotInstalled(String),
    #[error("{0}")]
    NotLoggedIn(String),
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Unsupported(String),
}

/// Contract implemented by each agent harness adapter.
pub trait Harness: Send + Sync {
    /// Stable identifier, matching `roles.harness` (e.g. `"claude-code"`).
    fn id(&self) -> &'static str;

    /// Check whether the program is installed and usable; never fails, reporting issues in fields.
    fn probe(&self, host: &HostEnv) -> Probe;

    /// Capabilities exposed to the engine so it can degrade cleanly when a feature is absent.
    fn capabilities(&self) -> Capabilities;

    /// Mounts, environment variables, and network access the harness itself needs in a sandbox.
    fn sandbox_needs(&self, host: &HostEnv) -> SandboxNeeds;

    /// Write harness-specific files beyond the generic context folder under `run.run_dir`.
    fn inject(&self, run: &RunContext) -> Result<(), HarnessError>;

    /// Build the headless command for a fresh or resumed run.
    fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError>;

    /// Encode a follow-up message for the transport declared in [`Capabilities::steer`].
    fn encode_message(&self, text: &str) -> Vec<u8>;

    /// Parse one stdout line into zero or more [`SessionEvent`]s, updating `state`.
    fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent>;

    /// Parse one standard-error line the same way. Standard output is the story of a turn; standard
    /// error carries what it does not — Hermes prints the session's id there as the session is made,
    /// before any line of standard output — and the engine hands the adapter both. A harness that
    /// says nothing of note there needs no override.
    fn parse_stderr(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        let _ = (line, state);
        Vec::new()
    }

    /// Whether a line that is no event is the harness's own chatter: the readable log leaves it out.
    fn chatter(&self, line: &str) -> bool {
        let _ = line;
        false
    }

    /// Classify how the process ended from accumulated [`ParseState`] and [`ExitInfo`].
    fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd;

    /// Build the interactive command and hook files for the lead terminal.
    fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError>;

    /// Foreground command to log the harness in for agent runs, or `None` if not applicable.
    fn login(&self, host: &HostEnv) -> Option<CommandSpec>;

    /// What this run needs: `sandbox_needs`, and what is this run's own. May write under `run.run_dir` and
    /// under the harness's own folder; called before each process of the run, with or without a sandbox
    /// (the variables apply either way, the mounts only in one).
    fn run_needs(&self, run: &RunContext, host: &HostEnv) -> Result<SandboxNeeds, HarnessError> {
        let _ = run;
        Ok(self.sandbox_needs(host))
    }

    /// The folder the harness keeps for a card, removed when the card is cleaned up.
    fn card_state(&self, card: CardId, host: &HostEnv) -> Option<PathBuf> {
        let _ = (card, host);
        None
    }

    /// The harness's quota windows, by its own status command on the tool's own login. Never fails:
    /// what cannot be read is no reading.
    fn quota(&self, host: &HostEnv, now: Timestamp) -> Vec<QuotaReading> {
        let _ = (host, now);
        Vec::new()
    }
}

/// Ordered registry of available harness adapters.
pub struct HarnessSet {
    harnesses: Vec<Box<dyn Harness>>,
}

impl HarnessSet {
    /// Standard adapters: `claude-code`, `hermes` and `agy`, plus `fake` and `fake-oneshot` when `fake`
    /// is `true`.
    pub fn standard(fake: bool) -> HarnessSet {
        let mut set = HarnessSet {
            harnesses: vec![
                Box::new(claude::ClaudeCode),
                Box::new(hermes::Hermes),
                Box::new(agy::Agy),
            ],
        };
        if fake {
            set.harnesses.push(Box::new(fake::FakeHarness));
            set.harnesses.push(Box::new(fake::FakeOneShot));
        }
        set
    }

    /// Add `harness` or replace an existing adapter with the same [`Harness::id`].
    pub fn with(mut self, harness: Box<dyn Harness>) -> HarnessSet {
        if let Some(existing) = self.harnesses.iter_mut().find(|item| item.id() == harness.id()) {
            *existing = harness;
        } else {
            self.harnesses.push(harness);
        }
        self
    }

    pub fn get(&self, id: &str) -> Option<&dyn Harness> {
        self.harnesses.iter().find(|item| item.id() == id).map(AsRef::as_ref)
    }

    pub fn ids(&self) -> Vec<&'static str> {
        self.harnesses.iter().map(|item| item.id()).collect()
    }
}
