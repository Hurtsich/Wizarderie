//! Stub Claude Code adapter; C11 fills its body.

use wzdr_sandbox::SandboxNeeds;

use crate::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HostEnv, LeadContext, LeadSpec,
    ParseState, Probe, RunContext, SessionEnd, SessionEvent, Steer,
};

/// Claude Code adapter stub until C11 implements it.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClaudeCode;

impl Harness for ClaudeCode {
    fn id(&self) -> &'static str {
        "claude-code"
    }

    fn probe(&self, _host: &HostEnv) -> Probe {
        Probe { available: false, version: None, detail: "not built".to_owned() }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities { steer: Steer::Stdin, resume: true, usage: true, needs_network: true }
    }

    fn sandbox_needs(&self, _host: &HostEnv) -> SandboxNeeds {
        SandboxNeeds { mounts: Vec::new(), env: Vec::new(), network: true }
    }

    fn inject(&self, _run: &RunContext) -> Result<(), HarnessError> {
        Err(HarnessError::Unsupported("claude-code adapter is not built".to_owned()))
    }

    fn launch(&self, _run: &RunContext, _host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        Err(HarnessError::Unsupported("claude-code adapter is not built".to_owned()))
    }

    fn encode_message(&self, _text: &str) -> Vec<u8> {
        Vec::new()
    }

    fn parse(&self, _line: &str, _state: &mut ParseState) -> Vec<SessionEvent> {
        Vec::new()
    }

    fn end(&self, _state: &ParseState, exit: ExitInfo) -> SessionEnd {
        SessionEnd::Crashed {
            detail: format!(
                "claude-code adapter is not built (exit {:?}, signal {:?})",
                exit.code, exit.signal
            ),
        }
    }

    fn lead(&self, _lead: &LeadContext, _host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        Err(HarnessError::Unsupported("claude-code adapter is not built".to_owned()))
    }

    fn login(&self, _host: &HostEnv) -> Option<CommandSpec> {
        None
    }
}
