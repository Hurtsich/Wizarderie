//! The `hermes` adapter, a stub (plan §10.1): registered so that a role can name it; its own card fills it in.

use wzdr_sandbox::SandboxNeeds;

use crate::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HostEnv, LeadContext, LeadSpec,
    ParseState, Probe, RunContext, SessionEnd, SessionEvent, Steer,
};

/// What a stub says of itself.
const NOT_BUILT: &str = "not built yet";

/// Adapter of `hermes`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Hermes;

impl Harness for Hermes {
    fn id(&self) -> &'static str {
        "hermes"
    }

    fn probe(&self, _host: &HostEnv) -> Probe {
        Probe { available: false, version: None, detail: NOT_BUILT.to_owned() }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities { steer: Steer::None, resume: false, usage: false, needs_network: true }
    }

    fn sandbox_needs(&self, _host: &HostEnv) -> SandboxNeeds {
        SandboxNeeds { mounts: Vec::new(), env: Vec::new(), network: true }
    }

    fn inject(&self, _run: &RunContext) -> Result<(), HarnessError> {
        Ok(())
    }

    fn launch(&self, _run: &RunContext, _host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        Err(HarnessError::Unsupported(NOT_BUILT.to_owned()))
    }

    fn encode_message(&self, _text: &str) -> Vec<u8> {
        Vec::new()
    }

    fn parse(&self, _line: &str, _state: &mut ParseState) -> Vec<SessionEvent> {
        Vec::new()
    }

    fn end(&self, _state: &ParseState, exit: ExitInfo) -> SessionEnd {
        SessionEnd::Crashed { detail: format!("{NOT_BUILT} (exit {:?})", exit.code) }
    }

    fn lead(&self, _lead: &LeadContext, _host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        Err(HarnessError::Unsupported(NOT_BUILT.to_owned()))
    }

    fn login(&self, _host: &HostEnv) -> Option<CommandSpec> {
        None
    }
}
