#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Quota readings in the supervisor and each run's own cost (plan §10, C50).

mod support;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use support::{Rig, wait};
use wzdr_core::config::Config;
use wzdr_core::model::{Actor, EndCause, SandboxMode, Status};
use wzdr_core::ops::QuotaSource;
use wzdr_core::ports::{EnginePort, HarnessInfo};
use wzdr_engine::{Engine, EngineConfig, EngineHandle};
use wzdr_harness::fake::FakeHarness;
use wzdr_harness::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HarnessSet, HostEnv, LeadContext,
    LeadSpec, ParseState, Probe, RunContext, SessionEnd, SessionEvent,
};
use wzdr_sandbox::SandboxNeeds;

/// A script harness whose `Usage` cost subtracts `state.cost_before`, as Claude Code does.
#[derive(Clone)]
struct SessionCostHarness(support::ScriptHarness);

impl Harness for SessionCostHarness {
    fn id(&self) -> &'static str {
        "session-cost"
    }

    fn probe(&self, host: &HostEnv) -> Probe {
        self.0.probe(host)
    }

    fn capabilities(&self) -> Capabilities {
        self.0.capabilities()
    }

    fn sandbox_needs(&self, host: &HostEnv) -> SandboxNeeds {
        self.0.sandbox_needs(host)
    }

    fn inject(&self, run: &RunContext) -> Result<(), HarnessError> {
        self.0.inject(run)
    }

    fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        self.0.launch(run, host)
    }

    fn encode_message(&self, text: &str) -> Vec<u8> {
        self.0.encode_message(text)
    }

    fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        let mut events = FakeHarness.parse(line, state);
        for event in &mut events {
            if let SessionEvent::Usage(usage) = event {
                usage.cost_usd =
                    usage.cost_usd.map(|total| (total - state.cost_before.unwrap_or(0.0)).max(0.0));
                state.usage = usage.clone();
            }
        }
        events
    }

    fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd {
        self.0.end(state, exit)
    }

    fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        self.0.lead(lead, host)
    }

    fn login(&self, host: &HostEnv) -> Option<CommandSpec> {
        self.0.login(host)
    }
}

fn start_with_session_cost(rig: &Rig, harness: &SessionCostHarness) -> Arc<EngineHandle> {
    let known = [HarnessInfo {
        id: "session-cost".into(),
        available: true,
        version: None,
        detail: String::new(),
        reason: None,
        needs_network: false,
        suspension: None,
    }];
    let mut role = rig.store.roles().unwrap().into_iter().find(|r| r.name == "worker").unwrap();
    role.harness = "session-cost".into();
    role.sandbox = SandboxMode::Off;
    rig.store.save_role(&Actor::Human, &role, &known, 2).unwrap();

    let mut cfg = Config::initial();
    cfg.lead.harness = "session-cost".into();
    let config = EngineConfig {
        home: rig.home.clone(),
        config: cfg,
        fake_harness: false,
        tick_ms: 100,
        version: "test",
    };
    let harnesses = HarnessSet::standard(false).with(Box::new(harness.clone()));
    Engine::start_with(rig.store.clone(), config, harnesses).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn c50_t06_quota_recorded_while_running_across_all_ends() {
    let rig = Rig::new();
    let card1 = rig.card();
    let up1: PathBuf = rig.work(card1).join("up1");
    rig.harness.then(
        card1,
        format!(
            "started\n\
             say '{{\"event\":\"quota\",\"name\":\"five_hour\",\"used\":0.25,\"status\":\"allowed\"}}'\n\
             say '{{\"event\":\"quota\",\"name\":\"seven_day\",\"used\":0.60,\"status\":\"allowed\"}}'\n\
             echo up > {}\n\
             hold",
            up1.display()
        ),
    );
    let engine = rig.start();
    rig.read(&up1).await;

    // Two rows recorded while the run is still active.
    let windows = wait("two quota windows", || {
        let windows = rig.store.quota_windows().unwrap();
        (windows.len() == 2).then_some(windows)
    })
    .await;
    assert_eq!(windows[0].source, QuotaSource::Stream);
    let first_read_at = windows[0].read_at;

    // Run 1: stopped.
    let run1 = rig.run(card1, 0).await;
    engine.stop_run(run1.id).unwrap();
    let ended1 = rig.ended(run1.id).await;
    assert_eq!(ended1.cause, Some(EndCause::ByHuman));
    assert_eq!(rig.store.quota_windows().unwrap().len(), 2);

    // Run 2: failed, printing the exact same `five_hour` line (should write nothing).
    let card2 = rig.card();
    rig.harness.then(
        card2,
        "started\n\
         say '{\"event\":\"quota\",\"name\":\"five_hour\",\"used\":0.25,\"status\":\"allowed\"}'\n\
         exit 1",
    );
    let run2 = rig.run(card2, 0).await;
    let ended2 = rig.ended(run2.id).await;
    assert_eq!(ended2.cause, Some(EndCause::HarnessError));
    let after_same = rig.store.quota_windows().unwrap();
    assert_eq!(after_same.len(), 2);
    assert_eq!(after_same[0].read_at, first_read_at);

    // Run 3: succeeded, leaving the rows intact.
    let card3 = rig.card();
    let up3: PathBuf = rig.work(card3).join("up3");
    rig.harness.then(
        card3,
        format!(
            "started\n\
             say '{{\"event\":\"quota\",\"name\":\"five_hour\",\"used\":0.25,\"status\":\"allowed\"}}'\n\
             echo up > {}\n\
             read go\n\
             turn\n\
             hold",
            up3.display()
        ),
    );
    rig.read(&up3).await;
    let run3 = rig.run(card3, 0).await;
    rig.deliver(&run3);
    support::send(&engine, run3.id, "go").await;
    let ended3 = rig.ended(run3.id).await;
    assert_eq!(ended3.cause, Some(EndCause::Delivered));
    assert_eq!(rig.store.quota_windows().unwrap().len(), 2);

    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn c50_t07_session_cost_is_each_runs_own() {
    let rig = Rig::with(SandboxMode::Off);
    let harness = SessionCostHarness(support::ScriptHarness::default());
    let card1 = rig.card();
    let up1: PathBuf = rig.work(card1).join("up1");
    let up2: PathBuf = rig.work(card1).join("up2");

    // Process 1 (run 1): session total 0.010, then stopped.
    harness.0.then(
        card1,
        format!(
            "started s-shared\n\
             say '{{\"event\":\"usage\",\"input_tokens\":10,\"cost_usd\":0.010}}'\n\
             echo up > {}\n\
             hold",
            up1.display()
        ),
    );
    // Process 2 (run 2, resumed): session total 0.025 -> own cost 0.015.
    harness.0.then(
        card1,
        format!(
            "started s-shared\n\
             say '{{\"event\":\"usage\",\"input_tokens\":15,\"cost_usd\":0.025}}'\n\
             echo up > {}\n\
             read go\n\
             turn\n\
             hold",
            up2.display()
        ),
    );

    let engine = start_with_session_cost(&rig, &harness);
    rig.read(&up1).await;
    let run1 = rig.run(card1, 0).await;
    engine.stop_run(run1.id).unwrap();
    let ended1 = rig.ended(run1.id).await;
    assert!((ended1.usage.cost_usd.unwrap() - 0.010).abs() < 1e-12, "{:?}", ended1.usage.cost_usd);

    // Resume card1 by moving it back to todo.
    rig.store.move_card(&Actor::Human, card1, Status::Todo, None, None, 10).unwrap();
    rig.read(&up2).await;
    let run2 = rig.run(card1, 1).await;
    rig.deliver(&run2);
    support::send(&engine, run2.id, "go").await;
    let ended2 = rig.ended(run2.id).await;
    assert!((ended2.usage.cost_usd.unwrap() - 0.015).abs() < 1e-12, "{:?}", ended2.usage.cost_usd);

    // Card 2: one run whose first process leaves without delivering and is resumed once for its
    // nudge -> counts its two processes once (0.012 + 0.008 = 0.020).
    let card2 = rig.card();
    let up3: PathBuf = rig.work(card2).join("up3");
    harness.0.then(
        card2,
        "started s-nudge\n\
         say '{\"event\":\"usage\",\"input_tokens\":10,\"cost_usd\":0.012}'\n\
         turn",
    );
    harness.0.then(
        card2,
        format!(
            "started s-nudge\n\
             say '{{\"event\":\"usage\",\"input_tokens\":5,\"cost_usd\":0.020}}'\n\
             echo up > {}\n\
             read go\n\
             turn\n\
             hold",
            up3.display()
        ),
    );
    rig.read(&up3).await;
    let run3 = rig.run(card2, 0).await;
    rig.deliver(&run3);
    // Give the supervisor a moment to finish its nudge wait loop cleanly.
    tokio::time::sleep(Duration::from_millis(50)).await;
    support::send(&engine, run3.id, "go").await;
    let ended3 = rig.ended(run3.id).await;
    assert!((ended3.usage.cost_usd.unwrap() - 0.020).abs() < 1e-12, "{:?}", ended3.usage.cost_usd);

    engine.shutdown().await;
}
