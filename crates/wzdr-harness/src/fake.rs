//! Built-in fake harness for offline integration and end-to-end tests (plan §10.5).

use std::path::PathBuf;

use serde::Deserialize;
use wzdr_core::model::{Timestamp, Usage};
use wzdr_core::ops::QuotaReading;
use wzdr_core::transcript::{Action, Step};
use wzdr_sandbox::SandboxNeeds;

use crate::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HostEnv, LeadContext, LeadSpec,
    ParseState, Probe, RunContext, SessionEnd, SessionError, SessionEvent, Steer,
};

/// Prefix before each JSON event line emitted on stdout by `wzdr fake-agent`.
pub const FAKE_EVENT_PREFIX: &str = "wzdr-fake ";

/// Guest path where `wzdr-engine` mounts `self_exe` inside the sandbox (plan §12.2).
const GUEST_WZDR: &str = "/opt/wzdr/bin/wzdr";

/// Adapter for the built-in `wzdr fake-agent` subcommand.
#[derive(Debug, Clone, Copy, Default)]
pub struct FakeHarness;

impl Harness for FakeHarness {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn probe(&self, _host: &HostEnv) -> Probe {
        Probe {
            available: true,
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            detail: "built-in fake harness".to_owned(),
            reason: None,
        }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities { steer: Steer::Stdin, resume: true, usage: true, needs_network: false }
    }

    fn sandbox_needs(&self, _host: &HostEnv) -> SandboxNeeds {
        // The engine mounts `self_exe` at `/opt/wzdr/bin/wzdr` for every sandboxed run.
        SandboxNeeds { mounts: Vec::new(), env: Vec::new(), network: false }
    }

    fn inject(&self, _run: &RunContext) -> Result<(), HarnessError> {
        Ok(())
    }

    fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        let program = if run.sandboxed { PathBuf::from(GUEST_WZDR) } else { host.self_exe.clone() };
        let mut args = vec!["fake-agent".to_owned()];
        if let Some(session) = &run.resume {
            args.push("--resume".to_owned());
            args.push(session.clone());
        }
        Ok(CommandSpec { program, args, env: run.env.clone(), stdin: Vec::new() })
    }

    fn encode_message(&self, text: &str) -> Vec<u8> {
        let mut bytes =
            serde_json::to_vec(&serde_json::json!({ "text": text })).unwrap_or_default();
        bytes.push(b'\n');
        bytes
    }

    fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        let line = line.trim_end_matches(['\r', '\n']);
        let Some(rest) = line.strip_prefix(FAKE_EVENT_PREFIX) else {
            return Vec::new();
        };
        let Ok(raw) = serde_json::from_str::<RawEvent>(rest) else {
            return Vec::new();
        };
        match raw {
            RawEvent::Started { session } => {
                if state.session.is_none() {
                    state.session = Some(session.clone());
                }
                vec![SessionEvent::Started { session }]
            }
            // What the process did by itself has no answer to wait for.
            RawEvent::Activity { summary } => vec![
                SessionEvent::Step(Step::Does {
                    id: String::new(),
                    action: Action::Uses { tool: summary },
                }),
                SessionEvent::Step(Step::Answers {
                    id: String::new(),
                    output: String::new(),
                    ok: true,
                }),
            ],
            RawEvent::Says { text } => {
                vec![SessionEvent::Step(Step::Says { text, more: false })]
            }
            RawEvent::Runs { id, command } => {
                vec![SessionEvent::Step(Step::Does { id, action: Action::runs(&command, None) })]
            }
            RawEvent::Edits { id, path } => {
                vec![SessionEvent::Step(Step::Does { id, action: Action::Edits { path } })]
            }
            RawEvent::Answers { id, output, ok } => {
                vec![SessionEvent::Step(Step::Answers { id, output, ok })]
            }
            RawEvent::TurnEnded { ok } => {
                state.turns = state.turns.saturating_add(1);
                // As the real adapter: a turn refused a tool did not go through. A key is set, not
                // the whole scratch, which keeps the refusal.
                let ok = ok && state.scratch.get("refused").is_none();
                state.scratch["last_turn_ok"] = ok.into();
                vec![SessionEvent::TurnEnded { ok }]
            }
            RawEvent::Blocked { tool, reason } => {
                state.scratch["refused"] = tool.into();
                state.scratch["why"] = reason.into();
                Vec::new()
            }
            RawEvent::Usage {
                input_tokens,
                output_tokens,
                cache_read_tokens,
                cache_write_tokens,
                cost_usd,
            } => {
                let usage = Usage {
                    input_tokens,
                    output_tokens,
                    cache_read_tokens,
                    cache_write_tokens,
                    cost_usd,
                };
                // Usage events are cumulative per process, so each one replaces the previous total.
                state.usage = usage.clone();
                vec![SessionEvent::Usage(usage)]
            }
            RawEvent::RateLimit { status, reset_at } => {
                if status != "allowed" {
                    state.limit_reset_at = reset_at;
                }
                vec![SessionEvent::RateLimit { status, reset_at }]
            }
            RawEvent::Quota { name, label, used, reset_at, status } => {
                vec![SessionEvent::Quota(QuotaReading { name, label, used, reset_at, status })]
            }
            RawEvent::Error { kind, detail, reset_at } => {
                let error = match kind {
                    ErrorKind::Auth => SessionError::Auth(detail),
                    ErrorKind::Limit => {
                        if reset_at.is_some() {
                            state.limit_reset_at = reset_at;
                        }
                        SessionError::Limit(detail)
                    }
                    ErrorKind::Api => SessionError::Api(detail),
                };
                state.last_error = Some(error.clone());
                vec![SessionEvent::Error(error)]
            }
        }
    }

    fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd {
        let said = |key: &str| state.scratch.get(key).and_then(serde_json::Value::as_str);
        match &state.last_error {
            Some(SessionError::Auth(detail)) => {
                return SessionEnd::AuthFailed { detail: detail.clone() };
            }
            Some(SessionError::Limit(detail)) => {
                return SessionEnd::UsageLimit {
                    reset_at: state.limit_reset_at,
                    detail: detail.clone(),
                };
            }
            _ if let Some(tool) = said("refused") => {
                return SessionEnd::Blocked {
                    tool: tool.to_owned(),
                    reason: said("why").unwrap_or_default().to_owned(),
                };
            }
            Some(SessionError::Api(detail)) => {
                return SessionEnd::ApiError { detail: detail.clone() };
            }
            None => {}
        }
        if exit.signal.is_none() && exit.code == Some(0) && state.turns > 0 {
            let last_ok = state
                .scratch
                .get("last_turn_ok")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true);
            if last_ok {
                return SessionEnd::Completed;
            }
            return SessionEnd::ApiError { detail: "turn ended with ok=false".to_owned() };
        }
        let detail = match (exit.signal, exit.code) {
            (Some(signal), _) => format!("process killed by signal {signal}"),
            (None, Some(0)) => "process exited 0 without completing a turn".to_owned(),
            (None, Some(code)) => format!("process exited with code {code}"),
            (None, None) => "process exited without status".to_owned(),
        };
        SessionEnd::Crashed { detail }
    }

    fn lead(&self, lead: &LeadContext, _host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        Ok(LeadSpec {
            program: PathBuf::from("sh"),
            args: vec![
                "-c".to_owned(),
                "printf '%s\\n' \"$1\"".to_owned(),
                "sh".to_owned(),
                lead.prompt.clone(),
            ],
            env: lead.env.clone(),
            files: Vec::new(),
            resumed: lead.resume.is_some(),
        })
    }

    fn login(&self, _host: &HostEnv) -> Option<CommandSpec> {
        None
    }
}

/// The second fake harness (plan §10.2): it takes its messages from the run's inbox file and leaves
/// after each turn, as Hermes and `agy` do. Its events are the first one's.
#[derive(Debug, Clone, Copy, Default)]
pub struct FakeOneShot;

impl Harness for FakeOneShot {
    fn id(&self) -> &'static str {
        "fake-oneshot"
    }

    fn probe(&self, host: &HostEnv) -> Probe {
        FakeHarness.probe(host)
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities { steer: Steer::InboxFile, resume: true, usage: true, needs_network: false }
    }

    fn sandbox_needs(&self, host: &HostEnv) -> SandboxNeeds {
        FakeHarness.sandbox_needs(host)
    }

    fn inject(&self, run: &RunContext) -> Result<(), HarnessError> {
        FakeHarness.inject(run)
    }

    fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        let mut spec = FakeHarness.launch(run, host)?;
        spec.args.insert(1, "--oneshot".to_owned());
        Ok(spec)
    }

    fn encode_message(&self, text: &str) -> Vec<u8> {
        FakeHarness.encode_message(text)
    }

    fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        FakeHarness.parse(line, state)
    }

    fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd {
        FakeHarness.end(state, exit)
    }

    fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        FakeHarness.lead(lead, host)
    }

    fn login(&self, host: &HostEnv) -> Option<CommandSpec> {
        FakeHarness.login(host)
    }
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum RawEvent {
    Started {
        session: String,
    },
    Activity {
        summary: String,
    },
    Says {
        text: String,
    },
    Runs {
        id: String,
        command: String,
    },
    Edits {
        id: String,
        path: String,
    },
    Answers {
        id: String,
        #[serde(default)]
        output: String,
        #[serde(default = "default_true")]
        ok: bool,
    },
    TurnEnded {
        #[serde(default = "default_true")]
        ok: bool,
    },
    Blocked {
        tool: String,
        #[serde(default)]
        reason: String,
    },
    Usage {
        #[serde(default)]
        input_tokens: u64,
        #[serde(default)]
        output_tokens: u64,
        #[serde(default)]
        cache_read_tokens: u64,
        #[serde(default)]
        cache_write_tokens: u64,
        #[serde(default)]
        cost_usd: Option<f64>,
    },
    RateLimit {
        status: String,
        #[serde(default)]
        reset_at: Option<Timestamp>,
    },
    Quota {
        name: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        used: Option<f64>,
        #[serde(default)]
        reset_at: Option<Timestamp>,
        #[serde(default)]
        status: Option<String>,
    },
    Error {
        kind: ErrorKind,
        #[serde(alias = "message", default)]
        detail: String,
        #[serde(default)]
        reset_at: Option<Timestamp>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ErrorKind {
    #[serde(alias = "auth_failed")]
    Auth,
    #[serde(alias = "usage_limit")]
    Limit,
    #[serde(alias = "api_error")]
    Api,
}
