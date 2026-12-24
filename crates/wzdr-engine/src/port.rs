//! What the server asks of the engine (`wzdr_core::ports::EnginePort`).

use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::Ordering;
use std::time::Duration;

use wzdr_core::changes::{CardChanges, FileLines};
use wzdr_core::config::Config;
use wzdr_core::dispatch::suspension;
use wzdr_core::error::Error;
use wzdr_core::model::{CardId, EndCause, RunId, RunKind};
use wzdr_core::ops::{DiagFacts, HarnessCaps};
use wzdr_core::ports::{
    ConfigView, DeliverRequest, Deliverable, DeliverableFile, Delivery, EnginePort, EngineStatus,
    HarnessInfo, LeadLaunch,
};
use wzdr_core::setup::{self, SetupFacts, SetupState};
use wzdr_core::snapshot::Snapshot;
use wzdr_core::transcript::{Activity, Transcript};
use wzdr_harness::{LeadContext, Steer, steer};
use wzdr_sandbox::backend_name;

use crate::ctx::{Ctx, create_dir, lock};
use crate::{EngineHandle, changes, deliver, diag, dispatcher, skills, transcript};

/// What git is given at a handover: less than the minute a command line waits for its answer.
const HANDOVER_STATUS_SECS: u64 = 30;

/// How long `message_run` waits for the session to take a message.
const WRITE_WAIT: Duration = Duration::from_secs(5);

/// The live run `run`, or the refusal that says why it is not one.
fn over(ctx: &Ctx, run: RunId) -> Result<(), Error> {
    let found = ctx.store.run(run)?;
    if found.ended_at.is_some() || !lock(&ctx.live).contains_key(&run) {
        return Err(Error::Conflict(format!("run {run} is over: nothing reaches it any more")));
    }
    Ok(())
}

impl EnginePort for EngineHandle {
    fn poke(&self) {
        self.ctx.poke();
    }

    fn snapshot(&self) -> Result<Snapshot, Error> {
        dispatcher::snapshot(&self.ctx)
    }

    fn status(&self) -> EngineStatus {
        Self::status_of(&self.ctx)
    }

    fn reprobe(&self) {
        self.ctx.forget_probes();
        self.ctx.forget_failed_sandbox();
    }

    fn branch_tip(&self, card: CardId) -> Result<Option<String>, Error> {
        let card = self.ctx.store.card(card)?;
        let project = self.ctx.project_of(&card)?;
        self.ctx.repo(&project)?.tip(card.id).map_err(crate::ctx::git_error)
    }

    fn uncommitted(&self, card: CardId, run: RunId) -> Result<Vec<String>, Error> {
        let card = self.ctx.store.card(card)?;
        let project = self.ctx.project_of(&card)?;
        let repo = self.ctx.repo(&project)?;
        let at = repo.workspace(card.id, &self.ctx.objects_root()).path;
        if !at.exists() {
            return Ok(Vec::new());
        }
        // Beside the running session's folders, never among them.
        let scratch = self.ctx.run_dir(run).join("handover");
        let asked = crate::status::uncommitted(
            &self.ctx,
            &repo,
            &project,
            &card,
            run,
            "handover",
            scratch.join("tmp"),
            HANDOVER_STATUS_SECS,
            Some(scratch.join("git")),
        );
        // Called from a blocking task of the server's runtime.
        let files = tokio::runtime::Handle::current().block_on(asked);
        let _ = std::fs::remove_dir_all(&scratch);
        // A sandbox that does not run, or a git that does not answer, must not hold every card: the
        // merge asks again, and stops there.
        Ok(files.unwrap_or_else(|error| {
            tracing::warn!(run, "the worktree is not looked at before the handover: {error}");
            Vec::new()
        }))
    }

    fn reviewed_sha(&self, run: RunId) -> Result<Option<String>, Error> {
        Ok(lock(&self.ctx.live).get(&run).and_then(|live| live.reviewed.clone()))
    }

    fn stop_run(&self, run: RunId) -> Result<(), Error> {
        over(&self.ctx, run)?;
        if let Some(live) = lock(&self.ctx.live).get(&run) {
            live.stop(EndCause::ByHuman);
        }
        Ok(())
    }

    fn message_run(&self, run: RunId, text: &str) -> Result<Delivery, Error> {
        let ctx = &self.ctx;
        // A run that is over takes nothing: the words stay on the card, and the answer says so.
        if ctx.store.run(run)?.ended_at.is_some() {
            return Ok(Delivery::None);
        }
        let (slot, harness, kind) = match lock(&ctx.live).get(&run) {
            Some(live) => (live.stdin.clone(), live.harness.clone(), live.kind),
            None => return Ok(Delivery::None),
        };
        // A merge has no session.
        let Some(adapter) =
            harness.filter(|_| kind != RunKind::Merge).and_then(|id| ctx.harnesses.get(&id))
        else {
            return Ok(Delivery::None);
        };
        match adapter.capabilities().steer {
            Steer::None => Ok(Delivery::None),
            Steer::InboxFile => {
                let inbox = ctx.run_dir(run).join(steer::INBOX);
                // In the inbox is all that is known: the session has not necessarily taken it.
                Ok(if steer::append(&inbox, text).is_ok() {
                    Delivery::Queued
                } else {
                    Delivery::None
                })
            }
            Steer::Stdin => {
                let bytes = adapter.encode_message(text);
                // The lock is released before the wait: the run must stay able to end.
                let written = lock(&slot).as_ref().map(|stdin| stdin.send_acked(bytes));
                let acked = written.is_some_and(|w| w.recv_timeout(WRITE_WAIT).unwrap_or(false));
                Ok(if acked { Delivery::Written } else { Delivery::None })
            }
        }
    }

    fn run_log(&self, run: RunId, tail: usize) -> Result<Vec<String>, Error> {
        self.ctx.store.run(run)?;
        let path = self.ctx.run_dir(run).join("log.jsonl");
        let content = match fs::read(&path) {
            Ok(content) => content,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(Error::Internal(format!("cannot read {}: {e}", path.display()))),
        };
        let lines: Vec<String> =
            String::from_utf8_lossy(&content).lines().map(str::to_owned).collect();
        let skipped = lines.len().saturating_sub(tail);
        Ok(lines.into_iter().skip(skipped).collect())
    }

    fn run_transcript(&self, run: RunId) -> Result<Transcript, Error> {
        transcript::transcript(&self.ctx, run)
    }

    fn activity(&self) -> Vec<Activity> {
        let live = lock(&self.ctx.live);
        let mut active: Vec<Activity> = live
            .iter()
            .map(|(run, live)| Activity {
                run: *run,
                card: live.card,
                doing: live.doing.clone(),
                since: live.doing_since,
            })
            .collect();
        active.sort_by_key(|activity| activity.run);
        active
    }

    fn card_changes(&self, card: CardId) -> Result<CardChanges, Error> {
        changes::card_changes(&self.ctx, card)
    }

    fn card_file_lines(
        &self,
        card: CardId,
        path: &str,
        from: Option<&str>,
    ) -> Result<FileLines, Error> {
        changes::file_lines(&self.ctx, card, path, from)
    }

    fn setup(&self) -> Result<SetupState, Error> {
        setup_state(&self.ctx)
    }

    fn lead_launch(&self) -> Result<LeadLaunch, Error> {
        let ctx = &self.ctx;
        // Until the installation has a lead and a project, the lead's tab is the assistant's: the
        // user's own command, with the board's address and no token (plan I3 §12.1).
        let state = setup_state(ctx)?;
        let undone = |id: &str| state.steps.iter().any(|step| step.id == id && !step.done);
        if undone("lead") || undone("project") {
            return Ok(assistant_launch(ctx));
        }
        let settings = ctx.store.settings()?;
        let projects = ctx.store.projects()?;
        let mut open = projects.iter().filter(|p| p.archived_at.is_none());
        let project = match &settings.lead_project {
            Some(slug) => open.find(|p| p.slug == *slug),
            None => open.min_by_key(|p| p.id),
        };
        let project = project.ok_or_else(|| {
            Error::Conflict(
                "there is no project for the lead: register one with `wzdr init`".into(),
            )
        })?;
        let id = &ctx.config.lead.harness;
        let adapter = ctx.harnesses.get(id).ok_or_else(|| {
            Error::Conflict(format!("there is no harness `{id}`: set `lead.harness`"))
        })?;
        let token_path = ctx.home.join("lead.token");
        let token = fs::read_to_string(&token_path)
            .map_err(|e| Error::Internal(format!("cannot read {}: {e}", token_path.display())))?;
        let state = ctx.store.lead_state()?;
        let lead = LeadContext {
            home: ctx.home.clone(),
            cwd: project.repo.clone().into(),
            prompt: skills::lead_prompt().to_owned(),
            resume: state.session.filter(|_| state.harness.as_ref() == Some(id)),
            env: vec![
                ("WZDR_URL".to_owned(), ctx.server_url()),
                ("WZDR_TOKEN".to_owned(), token.trim().to_owned()),
            ],
            hook_command: format!("{} lead hook stop", quoted(&ctx.host.self_exe)),
        };
        let spec =
            adapter.lead(&lead, &ctx.host_for(id)).map_err(|e| Error::Conflict(e.to_string()))?;
        for (path, content) in &spec.files {
            if let Some(parent) = path.parent() {
                create_dir(parent)?;
            }
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(path)
                .and_then(|mut file| file.write_all(content.as_bytes()))
                .map_err(|e| Error::Internal(format!("cannot write {}: {e}", path.display())))?;
        }
        Ok(LeadLaunch {
            program: spec.program.display().to_string(),
            args: spec.args,
            env: spec.env,
            cwd: project.repo.clone(),
            resumed: spec.resumed,
            assistant: false,
        })
    }

    fn deliver(&self, request: &DeliverRequest) -> Result<Deliverable, Error> {
        deliver::deliver(&self.ctx, request)
    }

    fn locate_deliverables(&self, rows: Vec<Deliverable>) -> Result<Vec<Deliverable>, Error> {
        deliver::locate(&self.ctx, rows)
    }

    fn deliverable_file(&self, id: i64) -> Result<DeliverableFile, Error> {
        deliver::open(&self.ctx, id)
    }

    fn harness_caps(&self) -> Vec<HarnessCaps> {
        let ctx = &self.ctx;
        ctx.harnesses
            .ids()
            .into_iter()
            .filter_map(|id| {
                let adapter = ctx.harnesses.get(id)?;
                let can = adapter.capabilities();
                Some(HarnessCaps {
                    id: id.to_owned(),
                    steer: match can.steer {
                        Steer::None => "none",
                        Steer::Stdin => "stdin",
                        Steer::InboxFile => "inbox_file",
                    }
                    .to_owned(),
                    resume: can.resume,
                    usage: can.usage,
                    // The command that logs in, when the adapter has a login of its own.
                    login: adapter
                        .login(&ctx.host_for(id))
                        .map(|_| format!("wzdr harness login {id}")),
                })
            })
            .collect()
    }

    fn diag_facts(&self, lead_present: bool, lead_armed: bool) -> Result<DiagFacts, Error> {
        Ok(DiagFacts {
            version: self.version.to_owned(),
            started_at: self.started_at,
            tick_ms: self.tick_ms,
            ..diag::facts(&self.ctx, lead_present, lead_armed)?
        })
    }

    fn config(&self) -> ConfigView {
        let path = self.ctx.home.join("config.toml");
        // The content, never the file's date: a start rewrites an older file as it reads it.
        let on_disk = match std::fs::read_to_string(&path) {
            Ok(text) => Config::parse(&text).map(|(config, _)| config),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::initial()),
            Err(e) => Err(Error::Invalid(format!("config.toml cannot be read: {e}"))),
        };
        ConfigView {
            path: path.display().to_string(),
            config: self.ctx.config.clone(),
            changed: on_disk.as_ref().map_or(true, |config| *config != self.ctx.config),
            error: on_disk.err().map(|e| e.message().to_owned()),
        }
    }
}

/// What the installation holds, read where the dispatcher's status reads its own: the sandbox, the
/// harnesses' probes, the roles and the projects, and whether `git` runs.
fn setup_state(ctx: &Ctx) -> Result<SetupState, Error> {
    let status = EngineHandle::status_of(ctx);
    let roles = ctx.store.roles()?;
    let projects = ctx.store.projects()?;
    let git = wzdr_git::check_version().map(|_| ());
    Ok(setup::state(&SetupFacts {
        sandbox: &status.sandbox,
        git,
        harnesses: &status.harnesses,
        lead_harness: &ctx.config.lead.harness,
        roles: &roles,
        projects: &projects,
    }))
}

/// The assistant's launch: this binary and `setup`, in the user's home folder.
fn assistant_launch(ctx: &Ctx) -> LeadLaunch {
    let cwd = std::env::var("HOME")
        .ok()
        .filter(|home| !home.is_empty())
        .unwrap_or_else(|| ctx.home.display().to_string());
    LeadLaunch {
        program: ctx.host.self_exe.display().to_string(),
        args: vec!["setup".to_owned()],
        env: vec![
            ("WZDR_URL".to_owned(), ctx.server_url()),
            ("WZDR_HOME".to_owned(), ctx.home.display().to_string()),
        ],
        cwd,
        resumed: false,
        assistant: true,
    }
}

/// A path as one word of a shell line: the hook is a command line.
fn quoted(path: &std::path::Path) -> String {
    let text = path.display().to_string();
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+".contains(c);
    if text.chars().all(plain) { text } else { format!("'{}'", text.replace('\'', r"'\''")) }
}

impl EngineHandle {
    /// The harnesses' state and the sandbox's, as `status` answers them.
    pub(crate) fn status_of(ctx: &Ctx) -> EngineStatus {
        let facts = ctx.store.dispatch_facts().ok();
        let harnesses = ctx
            .harnesses
            .ids()
            .into_iter()
            .filter_map(|id| {
                let probe = ctx.probe(id)?;
                let facts = facts.as_ref()?;
                let state = wzdr_core::snapshot::HarnessState {
                    id: id.to_owned(),
                    available: probe.available,
                    detail: probe.detail.clone(),
                    reason: probe.reason.clone(),
                    needs_network: ctx.harnesses.get(id)?.capabilities().needs_network,
                    recent: facts
                        .recent_by_harness
                        .iter()
                        .find(|(name, _)| name == id)
                        .map(|(_, runs)| runs.clone())
                        .unwrap_or_default(),
                    resumed_at: facts
                        .resumed_at
                        .iter()
                        .find(|(name, _)| name == id)
                        .map(|(_, at)| *at),
                };
                Some(HarnessInfo {
                    id: id.to_owned(),
                    available: probe.available,
                    version: probe.version,
                    detail: probe.detail,
                    reason: probe.reason,
                    needs_network: state.needs_network,
                    suspension: suspension(&state, ctx.now()),
                })
            })
            .collect();
        EngineStatus {
            harnesses,
            sandbox_backend: backend_name(&ctx.backend()).to_owned(),
            sandbox: ctx.sandbox_state(),
            running: u32::try_from(lock(&ctx.live).len()).unwrap_or(u32::MAX),
        }
    }
}

impl EngineHandle {
    /// How long a run whose card left is given before it is stopped: for the tests, which cannot
    /// wait `RECALL_GRACE_MS`.
    #[doc(hidden)]
    pub fn set_recall_grace_ms(&self, ms: u64) {
        self.ctx.recall_grace_ms.store(ms, Ordering::Relaxed);
    }

    /// How long a passed self-test of the sandbox is believed: for the tests, which cannot wait
    /// `SANDBOX_OK_FOR_MS`.
    #[doc(hidden)]
    pub fn set_sandbox_ok_for_ms(&self, ms: u64) {
        self.ctx.sandbox_ok_for_ms.store(ms, Ordering::Relaxed);
    }

    /// The claiming half of a tick, on launches of the caller's: for the test of a refused claim.
    #[doc(hidden)]
    pub fn claim_all(&self, launches: &[wzdr_core::snapshot::Launch]) {
        dispatcher::launch_all(&self.ctx, &self.runtime, launches);
    }
}
