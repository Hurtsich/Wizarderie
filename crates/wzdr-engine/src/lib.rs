//! The dispatcher, the run supervisor and the merge queue.
//!
//! [`Engine::start`] makes the sandbox, the skills and the runs left open ready, then runs the loop
//! of the dispatcher until [`EngineHandle::shutdown`]. The handle is what the server asks
//! (`wzdr_core::ports::EnginePort`).

mod changes;
mod ctx;
pub mod deliver;
mod diag;
mod dispatcher;
pub mod forge;
pub mod merge;
mod port;
pub mod prompt;
mod recover;
pub mod skills;
mod spec;
mod status;
mod supervisor;
mod transcript;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::runtime::Handle;
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use wzdr_core::config::Config;
use wzdr_core::error::Error;
use wzdr_core::model::EndCause;
use wzdr_harness::{HarnessSet, HostEnv};
use wzdr_sandbox::detect;
use wzdr_store::Store;

pub use ctx::Ctx;
pub use prompt::{ContextFile, SkillRef, first_message, skills_section};
pub use skills::{SyncReport, lead_prompt, role_prompt, sync};
pub use spec::{SpecInput, sandbox_spec};
pub use supervisor::{Finished, capture_sandboxed, run_sandboxed};

/// Reminders a session gets when its turn ends with nothing delivered.
pub const NUDGES: u32 = 1;
/// Between the SIGTERM and the SIGKILL of a run that is stopped.
pub const STOP_GRACE_MS: u64 = 10_000;
/// What a run whose card left its state is given to end by itself.
pub const RECALL_GRACE_MS: u64 = 300_000;
/// What a run that handed over is given to leave by itself.
pub const HANDOVER_GRACE_MS: u64 = 300_000;
/// How long a passed self-test of the sandbox is believed: a sandbox that breaks under a running
/// server is found by the next read after this, without a restart. A failure is believed for
/// `ctx::PROBE_FOR` — a broken sandbox is not tried again at every read.
pub const SANDBOX_OK_FOR_MS: u64 = 15_000;

/// The built-in roles whose prompt the engine gives at the first start.
const BUILTIN_ROLES: [&str; 3] = ["worker", "researcher", "qc"];

pub struct EngineConfig {
    /// `WZDR_HOME`.
    pub home: PathBuf,
    pub config: Config,
    pub fake_harness: bool,
    /// The longest wait between two ticks.
    pub tick_ms: u64,
    /// The version of the tool, written in the manifest of the skills.
    pub version: &'static str,
}

pub struct Engine;

impl Engine {
    /// Needs a Tokio runtime: the runs are tasks of the one it is called in.
    pub fn start(store: Arc<Store>, config: EngineConfig) -> Result<Arc<EngineHandle>, Error> {
        let harnesses = HarnessSet::standard(config.fake_harness);
        Engine::start_with(store, config, harnesses)
    }

    pub fn start_with(
        store: Arc<Store>,
        config: EngineConfig,
        harnesses: HarnessSet,
    ) -> Result<Arc<EngineHandle>, Error> {
        let runtime = Handle::try_current()
            .map_err(|_| Error::Internal("the engine starts inside a Tokio runtime".into()))?;
        let EngineConfig { home, config, tick_ms, version, fake_harness: _ } = config;
        ctx::create_dir(&home)?;
        // Mounts and git want the paths as the kernel sees them.
        let home = std::fs::canonicalize(&home)
            .map_err(|e| Error::Internal(format!("cannot resolve {}: {e}", home.display())))?;
        let self_exe = std::env::current_exe()
            .map_err(|e| Error::Internal(format!("the running program has no path: {e}")))?;
        let path = std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).collect())
            .unwrap_or_default();
        let host =
            HostEnv { home: home.clone(), self_exe, path, program_override: None, auth_mode: None };
        let ctx = Arc::new(Ctx::new(store, harnesses, home, config, detect(), host));
        // Said at the start rather than at the first launch.
        let sandbox = ctx.sandbox_state();
        if !sandbox.ok {
            tracing::warn!("no sandbox: {}", sandbox.detail);
        }
        let events = ctx.store.subscribe();
        give_skills(&ctx, version)?;
        recover::recover(&ctx)?;
        merge::finish_interrupted(&ctx)?;

        let stop = watch::Sender::new(false);
        let changed = Arc::new(Notify::new());
        dispatcher::listen(ctx.clone(), events, changed.clone(), stop.subscribe());
        let every = Duration::from_millis(tick_ms);
        let task = runtime.spawn(dispatcher::run(ctx.clone(), changed, every, stop.subscribe()));
        let started_at = ctx.now();
        Ok(Arc::new(EngineHandle {
            ctx,
            version,
            tick_ms,
            started_at,
            runtime,
            stop,
            dispatcher: Mutex::new(Some(task)),
        }))
    }
}

/// Installs the skills, gives the built-in roles their prompt.
fn give_skills(ctx: &Ctx, version: &str) -> Result<(), Error> {
    let report = sync(&ctx.home, version)?;
    let roles = ctx.store.roles()?;
    for name in BUILTIN_ROLES {
        if let Some(prompt) = role_prompt(name)
            && roles.iter().any(|role| role.name == name)
        {
            ctx.store.seed_role_prompt(name, prompt, ctx.now())?;
        }
    }
    if !report.replaced.is_empty() || !report.kept.is_empty() {
        let data = serde_json::to_value(&report)
            .map_err(|e| Error::Internal(format!("the report of the skills: {e}")))?;
        ctx.store.note_system("skills.synced", data, ctx.now())?;
    }
    Ok(())
}

pub struct EngineHandle {
    ctx: Arc<Ctx>,
    /// What the diagnostic says of this process (plan I4 §8.5).
    version: &'static str,
    tick_ms: u64,
    started_at: wzdr_core::model::Timestamp,
    runtime: Handle,
    stop: watch::Sender<bool>,
    dispatcher: Mutex<Option<JoinHandle<()>>>,
}

impl EngineHandle {
    /// The period of the reads of the pull requests: for the tests, which cannot wait
    /// `forge::PR_POLL_SECS`.
    #[doc(hidden)]
    pub fn set_pull_poll_ms(&self, ms: u64) {
        self.ctx.forge.poll_ms.store(ms, Ordering::Relaxed);
    }

    /// How long a run that handed over is given before it is stopped: for the tests, which cannot
    /// wait `HANDOVER_GRACE_MS`.
    #[doc(hidden)]
    pub fn set_handover_grace_ms(&self, ms: u64) {
        self.ctx.handover_grace_ms.store(ms, Ordering::Relaxed);
    }

    /// Stops ticking, ends every run `stopped` / `server_shutdown`, and returns when they are over.
    /// Calling it again does nothing more.
    pub async fn shutdown(&self) {
        self.stop.send_replace(true);
        let task = self.dispatcher.lock().unwrap_or_else(PoisonError::into_inner).take();
        // The tick under way has claimed all it will once the loop is over.
        if let Some(task) = task
            && let Err(error) = task.await
        {
            tracing::error!("the dispatcher stopped: {error}");
        }
        loop {
            let ended = self.ctx.ended.notified();
            tokio::pin!(ended);
            // Listening before looking: a run that ends in between is not missed.
            ended.as_mut().enable();
            {
                let live = ctx::lock(&self.ctx.live);
                if live.is_empty() {
                    return;
                }
                for run in live.values() {
                    run.stop(EndCause::ServerShutdown);
                }
            }
            ended.await;
        }
    }
}
