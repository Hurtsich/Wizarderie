#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The loop: what is launched, what is held, and what the server is told.

mod support;

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use support::{Rig, ScriptHarness, git, send, wait};
use wzdr_core::config::Config;
use wzdr_core::dispatch::plan;
use wzdr_core::model::{Actor, SandboxMode, Status, Timestamp};
use wzdr_core::ops::{QuotaReading, QuotaSource};
use wzdr_core::ports::{EnginePort, HarnessInfo};
use wzdr_core::snapshot::Why;
use wzdr_engine::{Engine, EngineConfig};
use wzdr_harness::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HarnessSet, HostEnv, LeadContext,
    LeadSpec, ParseState, Probe, RunContext, SessionEnd, SessionEvent,
};
use wzdr_sandbox::SandboxNeeds;

/// Set for the child process of test 12.
const CHILD: &str = "WZDR_ENGINE_TEST_CHILD";

#[tokio::test(flavor = "multi_thread")]
async fn t12_without_a_sandbox_nothing_that_enforces_one_is_claimed() {
    // The engine finds its sandbox in `PATH`: the test runs again in a process whose `PATH` holds
    // git and nothing else.
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::Builder::new()
            .prefix("path-")
            .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
            .unwrap();
        let found = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|folder| folder.join("git"))
            .find(|git| git.is_file())
            .unwrap();
        std::os::unix::fs::symlink(found, dir.path().join("git")).unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "t12_without_a_sandbox_nothing_that_enforces_one_is_claimed"])
            .arg("--nocapture")
            .env("PATH", dir.path())
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let rig = Rig::with(SandboxMode::Enforced);
    let card = rig.card();
    let engine = rig.start();
    tokio::time::sleep(Duration::from_millis(700)).await;

    assert!(rig.store.runs(Some(card), false).unwrap().is_empty());
    let snapshot = engine.snapshot().unwrap();
    assert!(!snapshot.sandbox.ok);
    assert!(snapshot.sandbox.detail.contains("bwrap"), "{}", snapshot.sandbox.detail);
    assert!(matches!(plan(&snapshot).why[&card], Why::SandboxUnavailable { .. }));
    assert_eq!(engine.status().sandbox_backend, "none");
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t13_the_cap_of_a_role_holds_with_real_processes() {
    let rig = Rig::new();
    let cards = [rig.card(), rig.card(), rig.card()];
    let up: Vec<PathBuf> = cards.iter().map(|c| rig.work(*c).join("up")).collect();
    for (card, up) in cards.iter().zip(&up) {
        rig.harness
            .then(*card, format!("started; echo up > {}; read go; turn; hold", up.display()));
    }
    let engine = rig.start();

    rig.read(&up[0]).await;
    rig.read(&up[1]).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(rig.store.runs(Some(cards[2]), false).unwrap().is_empty());
    assert_eq!(engine.status().running, 2);

    let first = rig.run(cards[0], 0).await;
    rig.deliver(&first);
    send(&engine, first.id, "go").await;
    rig.read(&up[2]).await;
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t14_a_refused_claim_is_skipped_for_the_next_card() {
    let rig = Rig::new();
    let (first, second) = (rig.card(), rig.card());
    // Paused, so that only the test claims.
    rig.setting("dispatcher.paused", "on");
    let engine = rig.start();
    let mut snapshot = engine.snapshot().unwrap();
    snapshot.settings.paused = false;
    let launches = plan(&snapshot).launches;
    assert_eq!(launches.iter().map(|l| l.card).collect::<Vec<_>>(), [first, second]);

    let mine = rig.store.claim_run(&launches[0], 5).unwrap();
    engine.claim_all(&launches);
    let theirs = rig.run(second, 0).await;
    assert_eq!(rig.store.runs(Some(first), false).unwrap().len(), 1);
    assert_eq!(rig.store.run(mine.run.id).unwrap().ended_at, None);
    rig.ended(theirs.id).await;
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t19_the_status_and_the_snapshot_say_what_the_server_asks() {
    let rig = Rig::new();
    let card = rig.card();
    rig.harness.then(card, r#"say '{"event":"error","kind":"auth","detail":"no"}'; exit 1"#);
    let engine = rig.start();
    let run = rig.run(card, 0).await;
    rig.ended(run.id).await;
    rig.setting("dispatcher.paused", "on");

    let status = engine.status();
    let ids: Vec<&str> = status.harnesses.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids.len(), 4, "{ids:?}");
    let script = status.harnesses.iter().find(|h| h.id == "script").unwrap();
    assert_eq!((script.available, script.version.as_deref()), (true, Some("1")));
    assert!(script.suspension.is_some());
    let other = status.harnesses.iter().find(|h| h.id != "script").unwrap();
    assert!(!other.available && other.suspension.is_none());

    // A done card whose branch is one commit ahead.
    let done = rig.card_in(Status::InProgress, "user");
    let tree = rig.root.join("by-hand");
    git(
        &rig.repo,
        &["worktree", "add", "-q", "-b", &format!("card/{done}"), tree.to_str().unwrap()],
    );
    git(&tree, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let tip = git(&tree, &["rev-parse", "HEAD"]);
    rig.store.move_card(&Actor::Human, done, Status::Done, None, Some(&tip), 6).unwrap();
    let snapshot = engine.snapshot().unwrap();
    let facts = snapshot.cards.iter().find(|f| f.card.id == done).unwrap();
    assert_eq!(facts.branch_ahead, Some(1));
    assert_eq!(facts.project_problem, None);
    engine.shutdown().await;
}

/// Not one of the numbered: a repository that is gone holds its cards with the reason.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_without_its_repository_says_so() {
    let rig = Rig::new();
    let card = rig.card();
    std::fs::rename(&rig.repo, rig.root.join("moved")).unwrap();
    let engine = rig.start();
    let why = wait("the reason", || {
        let snapshot = engine.snapshot().unwrap();
        let facts = snapshot.cards.iter().find(|f| f.card.id == card)?;
        facts.project_problem.clone()
    })
    .await;
    assert!(why.contains("not the root of a git repository"), "{why}");
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn t20_the_lead_is_launched_with_its_token_and_its_files() {
    let rig = Rig::new();
    let engine = rig.start();

    let launch = engine.lead_launch().unwrap();
    assert_eq!(launch.program, "sh");
    assert_eq!(launch.cwd, rig.repo.display().to_string());
    assert!(!launch.resumed);
    let env = |name: &str| {
        launch.env.iter().find(|(held, _)| held == name).map(|(_, value)| value.clone())
    };
    assert_eq!(env("WZDR_TOKEN"), Some(rig.lead_token.clone()));
    assert_eq!(env("WZDR_URL"), Some("http://127.0.0.1:7717".into()));
    assert!(launch.args.iter().any(|arg| arg.contains("wzdr wait")), "the lead's prompt");
    let hook = std::fs::read_to_string(rig.home.join("lead/hook.txt")).unwrap();
    assert!(hook.ends_with(" lead hook stop"), "{hook}");

    rig.store.set_lead_session("script", "sess", 5).unwrap();
    std::fs::write(rig.home.join("server.json"), r#"{"port": 41234}"#).unwrap();
    let launch = engine.lead_launch().unwrap();
    assert!(launch.resumed);
    assert!(launch.env.contains(&("WZDR_URL".into(), "http://127.0.0.1:41234".into())));
    engine.shutdown().await;
}

#[derive(Clone)]
struct QuotaPollHarness {
    id: &'static str,
    available: bool,
    calls: Arc<AtomicUsize>,
    inner: ScriptHarness,
}

impl Harness for QuotaPollHarness {
    fn id(&self) -> &'static str {
        self.id
    }

    fn probe(&self, _host: &HostEnv) -> Probe {
        Probe {
            available: self.available,
            version: Some("1".into()),
            detail: if self.available { "ok" } else { "unavailable" }.into(),
            reason: None,
        }
    }

    fn capabilities(&self) -> Capabilities {
        self.inner.capabilities()
    }

    fn sandbox_needs(&self, host: &HostEnv) -> SandboxNeeds {
        self.inner.sandbox_needs(host)
    }

    fn inject(&self, run: &RunContext) -> Result<(), HarnessError> {
        self.inner.inject(run)
    }

    fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        self.inner.launch(run, host)
    }

    fn encode_message(&self, text: &str) -> Vec<u8> {
        self.inner.encode_message(text)
    }

    fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent> {
        self.inner.parse(line, state)
    }

    fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd {
        self.inner.end(state, exit)
    }

    fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError> {
        self.inner.lead(lead, host)
    }

    fn login(&self, host: &HostEnv) -> Option<CommandSpec> {
        self.inner.login(host)
    }

    fn quota(&self, _host: &HostEnv, _now: Timestamp) -> Vec<QuotaReading> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        vec![QuotaReading {
            name: "five_hour".into(),
            label: None,
            used: Some(0.33),
            reset_at: None,
            status: Some("allowed".into()),
        }]
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn c50_t08_dispatcher_polls_quota_once_for_recent_available_harnesses() {
    let rig = Rig::with(SandboxMode::Off);
    let active_calls = Arc::new(AtomicUsize::new(0));
    let idle_calls = Arc::new(AtomicUsize::new(0));
    let unavail_calls = Arc::new(AtomicUsize::new(0));

    let active = QuotaPollHarness {
        id: "active-h",
        available: true,
        calls: active_calls.clone(),
        inner: ScriptHarness::default(),
    };
    let idle = QuotaPollHarness {
        id: "idle-h",
        available: true,
        calls: idle_calls.clone(),
        inner: ScriptHarness::default(),
    };
    let unavail = QuotaPollHarness {
        id: "unavail-h",
        available: false,
        calls: unavail_calls.clone(),
        inner: ScriptHarness::default(),
    };

    // Seed worker role to use `active-h`.
    let known = [
        HarnessInfo {
            id: "active-h".into(),
            available: true,
            version: None,
            detail: String::new(),
            reason: None,
            needs_network: false,
            suspension: None,
        },
        HarnessInfo {
            id: "idle-h".into(),
            available: true,
            version: None,
            detail: String::new(),
            reason: None,
            needs_network: false,
            suspension: None,
        },
    ];
    let mut role = rig.store.roles().unwrap().into_iter().find(|r| r.name == "worker").unwrap();
    role.harness = "active-h".into();
    role.sandbox = SandboxMode::Off;
    rig.store.save_role(&Actor::Human, &role, &known, 2).unwrap();

    let card = rig.card();
    let up: PathBuf = rig.work(card).join("up");
    active.inner.then(card, format!("started\necho up > {}\nread go\nturn\nhold", up.display()));

    let mut cfg = Config::initial();
    cfg.lead.harness = "active-h".into();
    let config = EngineConfig {
        home: rig.home.clone(),
        config: cfg,
        fake_harness: false,
        tick_ms: 100,
        version: "test",
    };
    let harnesses = HarnessSet::standard(false)
        .with(Box::new(active))
        .with(Box::new(idle))
        .with(Box::new(unavail));
    let engine = Engine::start_with(rig.store.clone(), config, harnesses).unwrap();

    rig.read(&up).await;
    let run = rig.run(card, 0).await;
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    rig.ended(run.id).await;

    let windows = wait("status quota window", || {
        let windows = rig.store.quota_windows().unwrap();
        windows.into_iter().find(|w| w.harness == "active-h" && w.source == QuotaSource::Status)
    })
    .await;
    assert_eq!(windows.name, "five_hour");
    assert_eq!(windows.used, Some(0.33));

    // Wait across several ticks: still asked only once, and never for idle or unavailable.
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert_eq!(active_calls.load(Ordering::SeqCst), 1);
    assert_eq!(idle_calls.load(Ordering::SeqCst), 0);
    assert_eq!(unavail_calls.load(Ordering::SeqCst), 0);

    engine.shutdown().await;
}
