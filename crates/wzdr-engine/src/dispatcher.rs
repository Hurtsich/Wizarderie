//! The loop (plan §8): build the snapshot, let `dispatch::plan` decide, claim, and hand each claimed
//! run to its own task.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use tokio::runtime::Handle;
use tokio::sync::{Notify, watch};
use tokio::time::sleep;
use wzdr_core::dispatch::plan;
use wzdr_core::error::Error;
use wzdr_core::model::{EndCause, Event, MergeMode, Repository, RunKind, Status};
use wzdr_core::ops::QuotaSource;
use wzdr_core::snapshot::{HarnessState, Launch, Snapshot, Why};
use wzdr_store::{Claimed, RunEnding};

use crate::ctx::{Ctx, Live, in_repository, lock};
use crate::{deliver, forge, merge, recover, supervisor};

const DEBOUNCE: Duration = Duration::from_millis(500);
const HOUSEKEEPING: Duration = Duration::from_secs(3_600);
/// How often the thread that reads the store's events looks whether it is to stop.
const LISTEN: Duration = Duration::from_millis(200);
/// How often a harness's status command is polled for quota windows (plan §5).
pub const QUOTA_POLL_SECS: u64 = 1_800;
/// Only harnesses with a run active or ended within this window are polled (plan §5).
pub const QUOTA_IDLE_SECS: u64 = 86_400;

/// The dispatcher's picture of the board, git and the harnesses included.
pub(crate) fn snapshot(ctx: &Ctx) -> Result<Snapshot, Error> {
    let facts = ctx.store.dispatch_facts()?;
    let projects = ctx.store.projects()?;
    let mut cards = facts.cards;
    let mut problems: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut more: BTreeMap<i64, Vec<Repository>> = BTreeMap::new();
    for card in &mut cards {
        let done = card.card.status == Status::Done && card.card.merged_sha.is_none();
        let Some(project) = projects.iter().find(|p| p.id == card.card.project_id) else {
            continue;
        };
        // The repository the card works in: a repository more, or the project's own.
        let project = match &card.card.repo {
            Some(name) => {
                let held = match more.entry(project.id) {
                    Entry::Occupied(held) => held.into_mut(),
                    Entry::Vacant(room) => room.insert(ctx.store.repos(&project.slug)?),
                };
                match held.iter().find(|r| &r.name == name) {
                    Some(repository) => in_repository(project, repository),
                    None => continue,
                }
            }
            None => project.clone(),
        };
        let path = project.repo.clone();
        if card.card.pull_request.is_some() {
            let reason = ctx.forge.detail(card.card.id);
            card.pull_request_detail = reason.as_ref().map(|r| r.sentence());
            card.pull_request_reason = reason;
        }
        // Git is asked about a repository once, and again while a card waits for its merge there.
        if !done && lock(&ctx.ready).contains(&path) {
            continue;
        }
        let problem = problems.entry(path.clone()).or_insert_with(|| match ctx.repo(&project) {
            Ok(_) => {
                lock(&ctx.ready).insert(path);
                None
            }
            Err(error) => Some(error.to_string()),
        });
        card.project_problem.clone_from(problem);
        // Of this card alone: the same repository's other cards go on working. Nothing else is asked of
        // git for a card: a tick, and each page that reads this picture, would pay it for every card
        // that waits for its merge.
        if done
            && problem.is_none()
            && project.merge_mode == MergeMode::PullRequest
            && card.card.pull_request.is_none()
            && let Ok(repo) = ctx.repo(&project)
        {
            card.project_problem = forge_problem(ctx, &repo, card.card.id);
        }
    }
    let of = |list: &[(String, _)], id: &str| -> Option<i64> {
        list.iter().find(|(name, _)| name == id).map(|(_, at)| *at)
    };
    let harnesses = ctx
        .harnesses
        .ids()
        .into_iter()
        .filter_map(|id| {
            let probe = ctx.probe(id)?;
            let recent = facts.recent_by_harness.iter().find(|(name, _)| name == id);
            Some(HarnessState {
                id: id.to_owned(),
                available: probe.available,
                detail: probe.detail,
                reason: probe.reason,
                needs_network: ctx.harnesses.get(id)?.capabilities().needs_network,
                recent: recent.map(|(_, runs)| runs.clone()).unwrap_or_default(),
                resumed_at: of(&facts.resumed_at, id),
            })
        })
        .collect();
    Ok(Snapshot {
        now: ctx.now(),
        settings: facts.settings,
        roles: facts.roles,
        cards,
        active: facts.active,
        harnesses,
        sandbox: ctx.sandbox_state(),
    })
}

/// Why a card of a project that merges by pull request cannot open one now. No network: what the
/// last fetch and the last try left is read.
fn forge_problem(ctx: &Ctx, repo: &wzdr_git::Repo, card: i64) -> Option<String> {
    match repo.remote_address(forge::REMOTE) {
        Ok(Some(_)) => {}
        Ok(None) => return Some(merge::no_remote()),
        Err(error) => return Some(error.to_string()),
    }
    if let Err(problem) = ctx.forge.program(&ctx.config, &ctx.host.path) {
        return Some(problem);
    }
    match repo.unpushed(forge::REMOTE) {
        Ok(Some(commits)) if commits > 0 => return Some(merge::unpushed(commits)),
        Ok(_) => {}
        Err(error) => return Some(error.to_string()),
    }
    ctx.forge.holding(card)
}

/// Claims each launch in turn. A claim the store refuses is skipped: somebody was there first.
pub(crate) fn launch_all(ctx: &Arc<Ctx>, runtime: &Handle, launches: &[Launch]) {
    for launch in launches {
        match ctx.store.claim_run(launch, ctx.now()) {
            Ok(claimed) => start(ctx, runtime, claimed),
            Err(Error::Conflict(why)) => tracing::debug!(card = launch.card, "not claimed: {why}"),
            Err(error) => tracing::error!(card = launch.card, "not claimed: {error}"),
        }
    }
}

fn start(ctx: &Arc<Ctx>, runtime: &Handle, claimed: Claimed) {
    let (run, kind) = (claimed.run.id, claimed.run.kind);
    let mut live = Live::new(claimed.card.id, kind, claimed.run.harness.clone());
    live.doing_since = claimed.run.started_at;
    lock(&ctx.live).insert(run, live);
    let ctx = ctx.clone();
    runtime.spawn(async move {
        let task = if kind == RunKind::Merge {
            tokio::spawn(merge::run(ctx.clone(), claimed))
        } else {
            tokio::spawn(supervisor::run(ctx.clone(), claimed))
        };
        if let Err(error) = task.await {
            tracing::error!(run, "the run's task stopped: {error}");
            let ending = RunEnding {
                cause: EndCause::Internal,
                note: Some(format!("the run's task stopped: {error}")),
                verify: None,
                reset_at: None,
                head_sha: None,
                usage: wzdr_core::model::Usage::default(),
            };
            // A run already ended is left as it is.
            if let Err(error) = ctx.store.end_run(run, &ending, ctx.now()) {
                tracing::error!(run, "{error}");
            }
        }
        lock(&ctx.live).remove(&run);
        ctx.ended.notify_waiters();
        ctx.poke();
    });
}

fn poll_quotas(
    ctx: &Arc<Ctx>,
    runtime: &Handle,
    snapshot: &Snapshot,
    asked: &std::sync::Mutex<BTreeMap<String, std::time::Instant>>,
) {
    let idle_ms = i64::try_from(QUOTA_IDLE_SECS).unwrap_or(i64::MAX).saturating_mul(1000);
    let idle_since = snapshot.now.saturating_sub(idle_ms);
    let period = Duration::from_secs(QUOTA_POLL_SECS);
    let mut due_harnesses = Vec::new();
    {
        let mut asked = lock(asked);
        for harness in &snapshot.harnesses {
            if !harness.available {
                continue;
            }
            let active = snapshot
                .active
                .iter()
                .any(|run| run.harness.as_deref() == Some(harness.id.as_str()));
            let recent = harness
                .recent
                .first()
                .and_then(|run| run.ended_at)
                .is_some_and(|ended_at| ended_at >= idle_since);
            if !active && !recent {
                continue;
            }
            let due = asked.get(&harness.id).is_none_or(|at| at.elapsed() >= period);
            if !due {
                continue;
            }
            asked.insert(harness.id.clone(), std::time::Instant::now());
            due_harnesses.push(harness.id.clone());
        }
    }
    for id in due_harnesses {
        let ctx = ctx.clone();
        runtime.spawn_blocking(move || {
            let Some(adapter) = ctx.harnesses.get(&id) else {
                return;
            };
            let now = ctx.now();
            let host = ctx.host_for(&id);
            for reading in adapter.quota(&host, now) {
                if let Err(error) = ctx.store.record_quota(&id, &reading, QuotaSource::Status, now)
                {
                    tracing::warn!(
                        harness = %id,
                        window = %reading.name,
                        "quota not recorded: {error}"
                    );
                }
            }
        });
    }
}

/// One tick. Returns the instant of the next retry the plan waits for.
fn tick(
    ctx: &Arc<Ctx>,
    runtime: &Handle,
    asked: &std::sync::Mutex<BTreeMap<String, std::time::Instant>>,
) -> Result<Option<i64>, Error> {
    let snapshot = snapshot(ctx)?;
    let plan = plan(&snapshot);
    launch_all(ctx, runtime, &plan.launches);
    poll_quotas(ctx, runtime, &snapshot, asked);
    if ctx.forge.due() {
        let ctx = ctx.clone();
        runtime.spawn_blocking(move || forge::round(&ctx));
    }
    Ok(plan
        .why
        .values()
        .filter_map(|why| match why {
            Why::RetryScheduled { at, .. } => Some(*at),
            _ => None,
        })
        .min())
}

/// Reads the store's events: tells the live runs of their card, and says that the board changed.
pub(crate) fn listen(
    ctx: Arc<Ctx>,
    events: Receiver<Event>,
    changed: Arc<Notify>,
    stop: watch::Receiver<bool>,
) {
    std::thread::spawn(move || {
        while !*stop.borrow() {
            let event = match events.recv_timeout(LISTEN) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            deliver::on_event(&ctx, &event);
            if event.kind == "card.archived" {
                // The look runs git in a sandbox: not on the thread that reads the journal.
                let its_ctx = ctx.clone();
                std::thread::spawn(move || {
                    if let Err(error) = merge::finish_interrupted(&its_ctx) {
                        tracing::warn!("the clean-up of an archived card: {error}");
                    }
                });
            }
            if let Some(card) = event.card_id {
                for live in lock(&ctx.live).values().filter(|live| live.card == card) {
                    live.wake.notify_one();
                }
            }
            changed.notify_one();
        }
    });
}

/// Ticks on every change of the board (debounced), on a poke and every `every`, until `stop`.
pub(crate) async fn run(
    ctx: Arc<Ctx>,
    changed: Arc<Notify>,
    every: Duration,
    mut stop: watch::Receiver<bool>,
) {
    let runtime = Handle::current();
    let asked = Arc::new(std::sync::Mutex::new(BTreeMap::new()));
    let mut housekeeping_at = tokio::time::Instant::now();
    while !*stop.borrow() {
        if tokio::time::Instant::now() >= housekeeping_at {
            housekeeping_at = tokio::time::Instant::now() + HOUSEKEEPING;
            let ctx = ctx.clone();
            runtime.spawn_blocking(move || {
                if let Err(error) = recover::housekeeping(&ctx) {
                    tracing::warn!("the day's clean-up: {error}");
                }
            });
        }
        let (its_ctx, its_runtime, its_asked) = (ctx.clone(), runtime.clone(), asked.clone());
        let retry = runtime.spawn_blocking(move || tick(&its_ctx, &its_runtime, &its_asked)).await;
        *lock(&ctx.ticked_at) = Some(ctx.now());
        let retry = match retry {
            Ok(Ok(retry)) => retry,
            Ok(Err(error)) => {
                tracing::warn!("the tick failed: {error}");
                None
            }
            Err(error) => {
                tracing::error!("the tick stopped: {error}");
                None
            }
        };
        let wait = retry.map_or(every, |at| {
            let left = u64::try_from(at - ctx.now()).unwrap_or(0);
            every.min(Duration::from_millis(left))
        });
        tokio::select! {
            () = changed.notified() => sleep(DEBOUNCE).await,
            () = ctx.poked.notified() => {}
            () = sleep(wait) => {}
            // The guard `wait_for` returns must not be held across an await.
            () = async { let _ = stop.wait_for(|stop| *stop).await; } => {}
        }
    }
}
