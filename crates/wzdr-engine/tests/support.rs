#![allow(clippy::unwrap_used, clippy::expect_used)]
// Each test file uses its own part of these.
#![allow(dead_code, clippy::new_without_default)]
//! A temporary home and repository, and `ScriptHarness`: an adapter whose command is `sh -c <script>`
//! printing the fake's event lines. The test plays the agent's part on the store.
//!
//! A run is sandboxed as the seeded roles say. On a machine whose sandbox does not run, the tests
//! fail, unless `WZDR_ALLOW_NO_SANDBOX=1`: the roles then have none, and the tests that are about the
//! sandbox say that they are skipped.

use std::collections::{HashMap, VecDeque};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use wzdr_core::config::Config;
use wzdr_core::model::{
    Actor, Card, CardId, NewCard, NewProject, Role, Run, RunId, RunKind, SandboxMode, Status,
};
use wzdr_core::ports::{EnginePort, HarnessInfo};
use wzdr_engine::{Engine, EngineConfig, EngineHandle};
use wzdr_harness::fake::FakeHarness;
use wzdr_harness::{
    Capabilities, CommandSpec, ExitInfo, Harness, HarnessError, HarnessSet, HostEnv, LeadContext,
    LeadSpec, ParseState, Probe, RunContext, SessionEnd, SessionEvent, Steer,
};
use wzdr_sandbox::{SandboxNeeds, detect, self_test};
use wzdr_store::Store;

/// What every script starts with.
const PREAMBLE: &str = r#"
say() { printf 'wzdr-fake %s\n' "$1"; }
started() { say "{\"event\":\"started\",\"session\":\"${1:-s-$WZDR_RUN}\"}"; }
turn() { say '{"event":"turn_ended"}'; }
usage() { say "{\"event\":\"usage\",\"input_tokens\":$1}"; }
hold() { while read -r _; do :; done; }
"#;

const WAIT: Duration = Duration::from_secs(30);

#[derive(Clone, Default)]
pub struct ScriptHarness {
    /// The scripts of a card's processes, in the order they are started.
    scripts: Arc<Mutex<HashMap<CardId, VecDeque<String>>>>,
    /// What each process was launched with.
    pub launches: Arc<Mutex<Vec<RunContext>>>,
}

impl ScriptHarness {
    pub fn then(&self, card: CardId, script: impl Into<String>) {
        self.scripts.lock().unwrap().entry(card).or_default().push_back(script.into());
    }

    pub fn launched(&self, run: RunId) -> Vec<RunContext> {
        self.launches.lock().unwrap().iter().filter(|c| c.run == run).cloned().collect()
    }
}

impl Harness for ScriptHarness {
    fn id(&self) -> &'static str {
        "script"
    }

    fn probe(&self, _host: &HostEnv) -> Probe {
        Probe { available: true, version: Some("1".into()), detail: "scripts".into() }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities { steer: Steer::Stdin, resume: true, usage: true, needs_network: false }
    }

    fn sandbox_needs(&self, _host: &HostEnv) -> SandboxNeeds {
        SandboxNeeds { mounts: Vec::new(), env: Vec::new(), network: false }
    }

    fn inject(&self, _run: &RunContext) -> Result<(), HarnessError> {
        Ok(())
    }

    fn launch(&self, run: &RunContext, _host: &HostEnv) -> Result<CommandSpec, HarnessError> {
        self.launches.lock().unwrap().push(run.clone());
        let script = self.scripts.lock().unwrap().get_mut(&run.card).and_then(VecDeque::pop_front);
        let script = script.unwrap_or_else(|| "exit 9".to_owned());
        Ok(CommandSpec {
            program: "sh".into(),
            args: vec!["-c".into(), format!("{PREAMBLE}\n{script}")],
            env: run.env.clone(),
            stdin: Vec::new(),
        })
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
        let mut spec = FakeHarness.lead(lead, host)?;
        spec.files.push((lead.home.join("lead/hook.txt"), lead.hook_command.clone()));
        Ok(spec)
    }

    fn login(&self, _host: &HostEnv) -> Option<CommandSpec> {
        None
    }
}

/// A line on the real standard error: the test harness captures `eprintln!`, not this.
fn say(line: &str) {
    std::io::stderr().write_all(format!("{line}\n").as_bytes()).unwrap();
}

/// Whether the sandbox runs here; a test about it returns early when this is `false`.
pub fn sandbox() -> bool {
    match self_test(&detect()) {
        Ok(()) => true,
        Err(error) if std::env::var_os("WZDR_ALLOW_NO_SANDBOX").is_some() => {
            say(&format!("skipped, no sandbox runs here: {error}"));
            false
        }
        Err(error) => panic!("no sandbox: {error} (WZDR_ALLOW_NO_SANDBOX=1 skips)"),
    }
}

pub struct Rig {
    _dir: tempfile::TempDir,
    pub root: PathBuf,
    pub home: PathBuf,
    pub repo: PathBuf,
    pub store: Arc<Store>,
    pub harness: ScriptHarness,
    pub lead_token: String,
}

impl Rig {
    pub fn new() -> Rig {
        Rig::with(if sandbox() { SandboxMode::Enforced } else { SandboxMode::Off })
    }

    /// Both built-in roles run scripts, under `mode`.
    pub fn with(mode: SandboxMode) -> Rig {
        // Not under `/tmp`: the sandbox mounts the run's own folder there.
        let dir = tempfile::Builder::new()
            .prefix("engine-")
            .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
            .unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (home, repo) = (root.join("home"), root.join("repo"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Test"]);
        git(&repo, &["config", "user.email", "test@wzdr.invalid"]);
        std::fs::write(repo.join("README.md"), "demo\n").unwrap();
        git(&repo, &["add", "README.md"]);
        git(&repo, &["commit", "-qm", "start"]);

        let store = Arc::new(Store::open(&home.join("wzdr.db"), &home.join("backups"), 1).unwrap());
        let (_, lead_token) = store.ensure_tokens(1).unwrap().unwrap();
        std::fs::write(home.join("lead.token"), format!("{lead_token}\n")).unwrap();
        let project = NewProject {
            slug: "demo".into(),
            name: "Demo".into(),
            repo: repo.display().to_string(),
            main_branch: Some("main".into()),
            verify_cmd: None,
        };
        store.create_project(&Actor::Human, &project, 1).unwrap();
        let rig = Rig {
            _dir: dir,
            root,
            home,
            repo,
            store,
            harness: ScriptHarness::default(),
            lead_token,
        };
        for name in ["worker", "qc"] {
            rig.role(name, |role| {
                role.harness = "script".into();
                role.sandbox = mode;
            });
        }
        rig
    }

    pub fn role(&self, name: &str, change: impl FnOnce(&mut Role)) {
        let mut role = self.store.roles().unwrap().into_iter().find(|r| r.name == name).unwrap();
        change(&mut role);
        let script = HarnessInfo {
            id: "script".into(),
            available: true,
            version: None,
            detail: String::new(),
            needs_network: false,
            suspension: None,
        };
        self.store.save_role(&Actor::Human, &role, &[script], 2).unwrap();
    }

    pub fn setting(&self, key: &str, value: &str) {
        self.store.set_setting(&Actor::Human, key, value, 3).unwrap();
    }

    pub fn config() -> Config {
        let mut config = Config::initial();
        config.lead.harness = "script".into();
        config
    }

    pub fn start(&self) -> Arc<EngineHandle> {
        let config = EngineConfig {
            home: self.home.clone(),
            config: Rig::config(),
            fake_harness: false,
            tick_ms: 100,
            version: "test",
        };
        let harnesses = HarnessSet::standard(false).with(Box::new(self.harness.clone()));
        Engine::start_with(self.store.clone(), config, harnesses).unwrap()
    }

    /// A card titled `t` in `status`, for the worker, reviewed by the user unless said otherwise.
    pub fn card_in(&self, status: Status, reviewer: &str) -> CardId {
        let new = NewCard {
            project: "demo".into(),
            title: "t".into(),
            description: "what to do".into(),
            status: Some(status),
            priority: None,
            assignee: Some("worker".into()),
            reviewer: Some(reviewer.into()),
            parent_id: None,
            proposal: false,
        };
        self.store.create_card(&Actor::Human, &new, 4).unwrap().id
    }

    pub fn card(&self) -> CardId {
        self.card_in(Status::Todo, "user")
    }

    pub fn load(&self, card: CardId) -> Card {
        self.store.card(card).unwrap()
    }

    /// The card's kitchen, which a script writes in for the test to read.
    pub fn work(&self, card: CardId) -> PathBuf {
        self.home.join(format!("projects/demo/work/{card}-t"))
    }

    pub fn worktree(&self, card: CardId) -> PathBuf {
        self.repo.join(format!(".worktrees/card-{card}"))
    }

    /// The `n`th run of the card, from 0, once it exists.
    pub async fn run(&self, card: CardId, n: usize) -> Run {
        wait(&format!("run {n} of card {card}"), || {
            let mut runs = self.store.runs(Some(card), false).unwrap();
            runs.reverse();
            runs.into_iter().nth(n)
        })
        .await
    }

    pub async fn ended(&self, run: RunId) -> Run {
        wait(&format!("the end of run {run}"), || {
            Some(self.store.run(run).unwrap()).filter(|r| r.ended_at.is_some())
        })
        .await
    }

    /// The content of a file a script writes, once it holds a whole line.
    pub async fn read(&self, path: &Path) -> String {
        wait(&path.display().to_string(), || {
            std::fs::read_to_string(path).ok().filter(|text| text.ends_with('\n'))
        })
        .await
    }

    pub fn agent(&self, run: &Run) -> Actor {
        Actor::Agent {
            role: run.role.clone().unwrap(),
            instance: run.instance.unwrap(),
            run: run.id,
            card: run.card_id,
            kind: run.kind,
            harness: run.harness.clone().unwrap(),
        }
    }

    /// The agent hands its card over, as `wzdr card move <id> review` would.
    pub fn deliver(&self, run: &Run) {
        assert_eq!(run.kind, RunKind::Work);
        self.store.move_card(&self.agent(run), run.card_id, Status::Review, None, None, 5).unwrap();
    }

    pub fn kinds(&self, card: CardId) -> Vec<String> {
        let events = self.store.events_after(0, usize::MAX).unwrap();
        events.into_iter().filter(|e| e.card_id == Some(card)).map(|e| e.kind).collect()
    }
}

/// Writes `text` on the run's input. A script may act before the engine holds its input: the write
/// is tried until it is taken.
pub async fn send(engine: &EngineHandle, run: RunId, text: &str) {
    wait("the run's input", || engine.message_run(run, text).unwrap().then_some(())).await;
}

/// Polls until `found` answers, within a bound.
pub async fn wait<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "waited in vain for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}
