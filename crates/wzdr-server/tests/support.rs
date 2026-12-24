//! Shared test harness: real TCP server on port 0, in-memory store, and a fake `EnginePort`.
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::oneshot;
use ureq::Agent;
use wzdr_core::changes::{CardChanges, ChangeSet, FileLines, LineHunk};
use wzdr_core::config::Config;
use wzdr_core::dispatch::suspension;
use wzdr_core::error::Error;
use wzdr_core::model::{Actor, CardId, Run, RunId, Timestamp};
use wzdr_core::ops::{DiagFacts, HarnessCaps};
use wzdr_core::ports::{
    ConfigView, DeliverRequest, Deliverable, DeliverableFile, Delivery, EnginePort, EngineStatus,
    HarnessInfo, LeadLaunch,
};
use wzdr_core::setup::{self, SetupFacts, SetupState};
use wzdr_core::snapshot::{HarnessState, SandboxState, Snapshot};
use wzdr_core::transcript::{Action, Activity, Doing, Entry, Transcript};
use wzdr_server::{AppState, LeadWatch, bind, now, serve};
use wzdr_store::Store;

pub const FIXED_NOW: Timestamp = 1_800_000_000_000;

#[derive(Default)]
struct FakeInner {
    pokes: usize,
    branch_tips: HashMap<CardId, String>,
    reviewed_shas: HashMap<RunId, String>,
    dirty: Vec<String>,
    stop_calls: Vec<RunId>,
    message_calls: Vec<(RunId, String)>,
    message_reply: Option<Delivery>,
    run_logs: HashMap<RunId, Vec<String>>,
    snapshot_override: Option<Snapshot>,
    harnesses: Option<Vec<HarnessInfo>>,
    sandbox_ok: Option<bool>,
    lead_launch_error: Option<String>,
    setup_calls: usize,
    snapshot_calls: usize,
    status_calls: usize,
    caps_calls: usize,
    diag_calls: usize,
    config_calls: usize,
    /// Asked of `diag_facts`: whether the lead's session was present, and watching.
    diag_lead: Option<(bool, bool)>,
}

/// The engine's methods a route of the operations calls, and how many times each was.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct OpsCalls {
    pub snapshot: usize,
    pub status: usize,
    pub harness_caps: usize,
    pub diag_facts: usize,
    pub config: usize,
}

pub struct FakeEngine {
    store: Arc<Store>,
    inner: Mutex<FakeInner>,
    /// Where this fake reads delivered files, by their name.
    pub deliverable_dir: Mutex<Option<std::path::PathBuf>>,
}

impl FakeEngine {
    pub fn new(store: Arc<Store>) -> Self {
        Self { store, inner: Mutex::new(FakeInner::default()), deliverable_dir: Mutex::default() }
    }

    pub fn set_branch_tip(&self, card: CardId, sha: impl Into<String>) {
        self.inner.lock().unwrap().branch_tips.insert(card, sha.into());
    }

    /// What the worktree of every card holds uncommitted.
    pub fn set_dirty(&self, lines: Vec<String>) {
        self.inner.lock().unwrap().dirty = lines;
    }

    pub fn set_reviewed_sha(&self, run: RunId, sha: impl Into<String>) {
        self.inner.lock().unwrap().reviewed_shas.insert(run, sha.into());
    }

    pub fn set_message_reply(&self, delivery: Delivery) {
        self.inner.lock().unwrap().message_reply = Some(delivery);
    }

    pub fn set_run_log(&self, run: RunId, lines: Vec<String>) {
        self.inner.lock().unwrap().run_logs.insert(run, lines);
    }

    pub fn set_snapshot(&self, snapshot: Snapshot) {
        self.inner.lock().unwrap().snapshot_override = Some(snapshot);
    }

    pub fn fail_lead_launch(&self, message: impl Into<String>) {
        self.inner.lock().unwrap().lead_launch_error = Some(message.into());
    }

    /// How many times the server asked the engine for the state of the installation: a request
    /// the route refuses must not count (plan I3 §12.1).
    pub fn setup_calls(&self) -> usize {
        self.inner.lock().unwrap().setup_calls
    }

    /// How many times a route of the operations asked the engine for each thing it needs: a request
    /// the route refuses must count in none of them (GC33).
    pub fn ops_calls(&self) -> OpsCalls {
        let inner = self.inner.lock().unwrap();
        OpsCalls {
            snapshot: inner.snapshot_calls,
            status: inner.status_calls,
            harness_caps: inner.caps_calls,
            diag_facts: inner.diag_calls,
            config: inner.config_calls,
        }
    }

    /// What the last `diag_facts` was told of the lead.
    pub fn diag_lead(&self) -> Option<(bool, bool)> {
        self.inner.lock().unwrap().diag_lead
    }

    pub fn pokes(&self) -> usize {
        self.inner.lock().unwrap().pokes
    }

    pub fn stop_calls(&self) -> Vec<RunId> {
        self.inner.lock().unwrap().stop_calls.clone()
    }

    pub fn message_calls(&self) -> Vec<(RunId, String)> {
        self.inner.lock().unwrap().message_calls.clone()
    }

    fn default_harnesses() -> Vec<HarnessInfo> {
        vec![HarnessInfo {
            id: "claude-code".into(),
            available: true,
            version: Some("1.0.0-fake".into()),
            detail: "fake harness".into(),
            reason: None,
            needs_network: true,
            suspension: None,
        }]
    }
}

impl EnginePort for FakeEngine {
    fn poke(&self) {
        self.inner.lock().unwrap().pokes += 1;
    }

    fn snapshot(&self) -> Result<Snapshot, Error> {
        self.inner.lock().unwrap().snapshot_calls += 1;
        if let Some(snapshot) = self.inner.lock().unwrap().snapshot_override.clone() {
            return Ok(snapshot);
        }
        let facts = self.store.dispatch_facts()?;
        let timestamp = now();
        let resumed: HashMap<String, Timestamp> = facts.resumed_at.into_iter().collect();
        let mut recent_map: HashMap<String, Vec<_>> = facts.recent_by_harness.into_iter().collect();
        let configured =
            self.inner.lock().unwrap().harnesses.clone().unwrap_or_else(Self::default_harnesses);
        let harnesses = configured
            .into_iter()
            .map(|h| HarnessState {
                recent: recent_map.remove(&h.id).unwrap_or_default(),
                resumed_at: resumed.get(&h.id).copied(),
                id: h.id,
                available: h.available,
                detail: h.detail,
                reason: None,
                needs_network: h.needs_network,
            })
            .collect();
        let sandbox_ok = self.inner.lock().unwrap().sandbox_ok.unwrap_or(true);
        Ok(Snapshot {
            now: timestamp,
            settings: facts.settings,
            roles: facts.roles,
            cards: facts.cards,
            active: facts.active,
            harnesses,
            sandbox: SandboxState { ok: sandbox_ok, detail: "fake sandbox".into() },
        })
    }

    fn status(&self) -> EngineStatus {
        self.inner.lock().unwrap().status_calls += 1;
        let running = self
            .store
            .runs(None, true)
            .map(|runs| u32::try_from(runs.len()).unwrap_or(u32::MAX))
            .unwrap_or(0);
        let inner = self.inner.lock().unwrap();
        let base = inner.harnesses.clone().unwrap_or_else(Self::default_harnesses);
        let sandbox_ok = inner.sandbox_ok.unwrap_or(true);
        drop(inner);

        let facts = self.store.dispatch_facts().ok();
        let timestamp = now();
        let harnesses = base
            .into_iter()
            .map(|mut h| {
                if let Some(ref f) = facts {
                    let recent = f
                        .recent_by_harness
                        .iter()
                        .find(|(id, _)| id == &h.id)
                        .map(|(_, r)| r.clone())
                        .unwrap_or_default();
                    let resumed_at =
                        f.resumed_at.iter().find(|(id, _)| id == &h.id).map(|(_, at)| *at);
                    let state = HarnessState {
                        id: h.id.clone(),
                        available: h.available,
                        detail: h.detail.clone(),
                        reason: None,
                        needs_network: h.needs_network,
                        recent,
                        resumed_at,
                    };
                    h.suspension = suspension(&state, timestamp);
                }
                h
            })
            .collect();

        EngineStatus {
            harnesses,
            sandbox_backend: "bwrap".into(),
            sandbox: SandboxState { ok: sandbox_ok, detail: "fake sandbox".into() },
            running,
        }
    }

    fn branch_tip(&self, card: CardId) -> Result<Option<String>, Error> {
        Ok(self.inner.lock().unwrap().branch_tips.get(&card).cloned())
    }

    fn reviewed_sha(&self, run: RunId) -> Result<Option<String>, Error> {
        Ok(self.inner.lock().unwrap().reviewed_shas.get(&run).cloned())
    }

    fn run_transcript(&self, run: RunId) -> Result<Transcript, Error> {
        self.store.run(run)?;
        let said = Entry::Said { text: "<b>hello</b>".into() };
        Ok(Transcript { entries: vec![said], ..Transcript::default() })
    }

    fn activity(&self) -> Vec<Activity> {
        let runs = self.store.runs(None, true).unwrap_or_default();
        let does = |run: Run| Activity {
            run: run.id,
            card: run.card_id,
            doing: Doing::Does { action: Action::runs("cargo test", None) },
            since: run.started_at,
        };
        runs.into_iter().map(does).collect()
    }

    fn card_changes(&self, card: CardId) -> Result<CardChanges, Error> {
        self.store.card(card)?;
        Ok(CardChanges::Branch(ChangeSet { file_count: 1, ..ChangeSet::default() }))
    }

    /// Answers with what it was asked, as the only line.
    fn card_file_lines(
        &self,
        card: CardId,
        path: &str,
        from: Option<&str>,
    ) -> Result<FileLines, Error> {
        self.store.card(card)?;
        let lines = vec![format!("+{path}|{}", from.unwrap_or("-"))];
        let hunk = LineHunk { old_start: 0, new_start: 1, heading: String::new(), lines };
        Ok(FileLines::Lines { hunks: vec![hunk], cut: false })
    }

    fn stop_run(&self, run: RunId) -> Result<(), Error> {
        self.inner.lock().unwrap().stop_calls.push(run);
        Ok(())
    }

    fn message_run(&self, run: RunId, text: &str) -> Result<Delivery, Error> {
        let mut inner = self.inner.lock().unwrap();
        inner.message_calls.push((run, text.to_owned()));
        Ok(inner.message_reply.unwrap_or(Delivery::Written))
    }

    fn run_log(&self, run: RunId, tail: usize) -> Result<Vec<String>, Error> {
        let lines = self.inner.lock().unwrap().run_logs.get(&run).cloned().unwrap_or_default();
        let start = lines.len().saturating_sub(tail);
        Ok(lines[start..].to_vec())
    }

    fn setup(&self) -> Result<SetupState, Error> {
        let (harnesses, sandbox_ok) = {
            let mut inner = self.inner.lock().unwrap();
            inner.setup_calls += 1;
            (inner.harnesses.clone().unwrap_or_else(Self::default_harnesses), inner.sandbox_ok)
        };
        let sandbox =
            SandboxState { ok: sandbox_ok.unwrap_or(true), detail: "fake sandbox".into() };
        Ok(setup::state(&SetupFacts {
            sandbox: &sandbox,
            git: Ok(()),
            harnesses: &harnesses,
            lead_harness: "claude-code",
            roles: &self.store.roles()?,
            projects: &self.store.projects()?,
        }))
    }

    fn lead_launch(&self) -> Result<LeadLaunch, Error> {
        if let Some(msg) = &self.inner.lock().unwrap().lead_launch_error {
            return Err(Error::Internal(msg.clone()));
        }
        Ok(LeadLaunch {
            program: "claude".into(),
            args: vec!["--settings".into(), "lead.json".into()],
            env: vec![("WZDR_URL".into(), "http://127.0.0.1:7717".into())],
            cwd: "/tmp/repo".into(),
            resumed: false,
            assistant: false,
        })
    }

    fn deliver(&self, _request: &DeliverRequest) -> Result<Deliverable, Error> {
        Err(Error::Internal("not built".into()))
    }

    fn locate_deliverables(&self, rows: Vec<Deliverable>) -> Result<Vec<Deliverable>, Error> {
        Ok(rows
            .into_iter()
            .map(|row| Deliverable {
                download: wzdr_core::deliverable::shown_as(&row.file).is_none(),
                path: self
                    .deliverable_dir
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map(|dir| dir.join(&row.file).to_string_lossy().into_owned()),
                ..row
            })
            .collect())
    }

    fn deliverable_file(&self, id: i64) -> Result<DeliverableFile, Error> {
        let gone = || Error::NotFound(format!("there is no deliverable {id} to open"));
        let row = self.store.deliverable(id)?.ok_or_else(gone)?;
        let dir = self.deliverable_dir.lock().unwrap().clone().ok_or_else(gone)?;
        let file = std::fs::File::open(dir.join(&row.file)).map_err(|_| gone())?;
        let size = file.metadata().map_err(|_| gone())?.len();
        Ok(DeliverableFile { name: row.file, file, size })
    }

    fn harness_caps(&self) -> Vec<HarnessCaps> {
        self.inner.lock().unwrap().caps_calls += 1;
        vec![HarnessCaps {
            id: "claude-code".into(),
            steer: "stdin".into(),
            resume: true,
            usage: true,
            login: Some("wzdr harness login claude-code".into()),
        }]
    }

    fn diag_facts(&self, lead_present: bool, lead_armed: bool) -> Result<DiagFacts, Error> {
        let mut inner = self.inner.lock().unwrap();
        inner.diag_calls += 1;
        inner.diag_lead = Some((lead_present, lead_armed));
        let harnesses = inner.harnesses.clone().unwrap_or_else(Self::default_harnesses);
        let sandbox_ok = inner.sandbox_ok.unwrap_or(true);
        drop(inner);
        Ok(DiagFacts {
            now: now(),
            version: "0.0.0-test".into(),
            schema: wzdr_store::SCHEMA_VERSION,
            started_at: FIXED_NOW,
            db_bytes: 4096,
            wal_bytes: 0,
            first_event_at: self.store.first_event_at()?,
            last_backup_at: None,
            paused: false,
            last_tick_at: Some(now()),
            tick_ms: 30_000,
            sandbox_backend: "bwrap".into(),
            sandbox: SandboxState { ok: sandbox_ok, detail: "fake sandbox".into() },
            git: Some("git version 0".into()),
            repos: Vec::new(),
            harnesses,
            roles: self.store.roles()?,
            skills: Vec::new(),
            lead_present,
            lead_armed,
        })
    }

    fn uncommitted(&self, _: CardId, _: RunId) -> Result<Vec<String>, Error> {
        Ok(self.inner.lock().unwrap().dirty.clone())
    }

    fn config(&self) -> ConfigView {
        self.inner.lock().unwrap().config_calls += 1;
        ConfigView {
            path: "home/config.toml".into(),
            config: Config::initial(),
            changed: false,
            error: None,
        }
    }
}

pub struct TestServer {
    pub store: Arc<Store>,
    pub engine: Arc<FakeEngine>,
    pub watch: Arc<LeadWatch>,
    pub port: u16,
    pub user_token: String,
    pub lead_token: String,
    shutdown: Option<oneshot::Sender<()>>,
    join: Option<tokio::task::JoinHandle<Result<(), Error>>>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.join.take() {
            handle.abort();
        }
    }
}

impl TestServer {
    pub async fn start() -> Self {
        let store = Arc::new(Store::open_in_memory(FIXED_NOW).unwrap());
        let (user_token, lead_token) = store.ensure_tokens(FIXED_NOW).unwrap().unwrap();
        let engine = Arc::new(FakeEngine::new(Arc::clone(&store)));
        let watch = Arc::new(LeadWatch::new());
        let listener = bind(0).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = AppState {
            store: Arc::clone(&store),
            engine: Arc::clone(&engine) as Arc<dyn EnginePort>,
            watch: Arc::clone(&watch),
            started_at: FIXED_NOW,
            port,
            version: "0.1.0-test",
        };
        let (tx, rx) = oneshot::channel::<()>();
        let join = tokio::spawn(async move {
            serve(
                state,
                listener,
                Box::pin(async move {
                    let _ = rx.await;
                }),
            )
            .await
        });
        Self {
            store,
            engine,
            watch,
            port,
            user_token,
            lead_token,
            shutdown: Some(tx),
            join: Some(join),
        }
    }

    pub async fn shutdown(&mut self) -> Result<(), Error> {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.join.take() {
            handle.await.map_err(|e| Error::Internal(format!("server task panicked: {e}")))??;
        }
        Ok(())
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    pub fn http(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<&str>,
    ) -> HttpReply {
        let url = self.url(path);
        let method = method.to_owned();
        let token = token.map(str::to_owned);
        let body = body.map(str::to_owned);
        std::thread::spawn(move || send_raw(&method, &url, token.as_deref(), &[], body.as_deref()))
            .join()
            .unwrap()
    }

    pub fn http_headers(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> HttpReply {
        let url = self.url(path);
        let method = method.to_owned();
        let token = token.map(str::to_owned);
        let headers: Vec<(String, String)> =
            headers.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        let body = body.map(str::to_owned);
        std::thread::spawn(move || {
            let refs: Vec<(&str, &str)> =
                headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            send_raw(&method, &url, token.as_deref(), &refs, body.as_deref())
        })
        .join()
        .unwrap()
    }
}

pub struct HttpReply {
    pub status: u16,
    pub body: String,
    pub headers: Vec<(String, String)>,
}

impl HttpReply {
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| {
            panic!("invalid JSON ({e}) for status {}: {}", self.status, self.body)
        })
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn agent() -> Agent {
    ureq::config::Config::builder().http_status_as_error(false).build().new_agent()
}

fn send_raw(
    method: &str,
    url: &str,
    token: Option<&str>,
    extra: &[(&str, &str)],
    body: Option<&str>,
) -> HttpReply {
    let agent = agent();
    let response = match method {
        "GET" | "HEAD" | "DELETE" | "OPTIONS" => {
            let mut b = match method {
                "HEAD" => agent.head(url),
                "GET" => agent.get(url),
                "DELETE" => agent.delete(url),
                "OPTIONS" => agent.options(url),
                _ => unreachable!(),
            };
            if let Some(tok) = token {
                b = b.header("Authorization", &format!("Bearer {tok}"));
            }
            for (k, v) in extra {
                b = b.header(*k, *v);
            }
            b.call().unwrap()
        }
        "POST" | "PUT" | "PATCH" => {
            let mut b = match method {
                "POST" => agent.post(url),
                "PUT" => agent.put(url),
                "PATCH" => agent.patch(url),
                _ => unreachable!(),
            };
            if let Some(tok) = token {
                b = b.header("Authorization", &format!("Bearer {tok}"));
            }
            for (k, v) in extra {
                b = b.header(*k, *v);
            }
            if let Some(json) = body {
                b.header("Content-Type", "application/json").send(json).unwrap()
            } else {
                b.send_empty().unwrap()
            }
        }
        other => panic!("unsupported method {other}"),
    };
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .filter_map(|(k, v)| v.to_str().ok().map(|val| (k.as_str().to_owned(), val.to_owned())))
        .collect();
    let body = response.into_body().read_to_string().unwrap();
    HttpReply { status, body, headers }
}

pub fn create_project(srv: &TestServer, slug: &str) {
    srv.store
        .create_project(
            &Actor::Human,
            &wzdr_core::model::NewProject {
                slug: slug.into(),
                name: slug.into(),
                repo: format!("/tmp/{slug}"),
                main_branch: None,
                verify_cmd: None,
            },
            FIXED_NOW,
        )
        .unwrap();
}

/// What a browser holds of a session: the cookie it sends by itself, and the proof its page sends.
pub struct PageSession {
    /// `wzdr_session_<port>=<secret>`.
    pub cookie: String,
    pub proof: String,
}

impl PageSession {
    pub fn headers(&self) -> [(&str, &str); 2] {
        [("Cookie", &self.cookie), ("Wzdr-Proof", &self.proof)]
    }
}

/// Reads the session out of an answer of `POST /api/session`.
pub fn page_session(signed: &HttpReply) -> PageSession {
    assert_eq!(signed.status, 200, "{}", signed.body);
    let set_cookie = signed.header("set-cookie").expect("a session cookie");
    PageSession {
        cookie: set_cookie.split(';').next().unwrap().to_owned(),
        proof: signed.json()["proof"].as_str().expect("a proof").to_owned(),
    }
}

/// The session a page gets from `wzdr open`: a code of the user, spent once.
pub fn sign_in(srv: &TestServer) -> PageSession {
    let made = srv.http("POST", "/api/session/codes", Some(&srv.user_token), None);
    assert_eq!(made.status, 200, "{}", made.body);
    let code = made.json()["code"].as_str().unwrap().to_owned();
    let body = serde_json::json!({ "code": code }).to_string();
    page_session(&srv.http("POST", "/api/session", None, Some(&body)))
}
