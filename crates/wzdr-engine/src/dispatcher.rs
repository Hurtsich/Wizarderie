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
use wzdr_core::model::{EndCause, Event, Repository, RunKind, Status};
use wzdr_core::snapshot::{HarnessState, Launch, Snapshot, Why};
use wzdr_store::{Claimed, RunEnding};

use crate::ctx::{Ctx, Live, in_repository, lock};
use crate::{deliver, merge, recover, supervisor};

const DEBOUNCE: Duration = Duration::from_millis(500);
const HOUSEKEEPING: Duration = Duration::from_secs(3_600);
/// How often the thread that reads the store's events looks whether it is to stop.
const LISTEN: Duration = Duration::from_millis(200);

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
        // Git is asked about a repository once, and about the cards waiting for their merge.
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
        if done
            && problem.is_none()
            && let Ok(repo) = ctx.repo(&project)
        {
            card.branch_ahead = repo.ahead(card.card.id).unwrap_or_default();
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
    let live = Live::new(claimed.card.id, kind, claimed.run.harness.clone());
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

/// One tick. Returns the instant of the next retry the plan waits for.
fn tick(ctx: &Arc<Ctx>, runtime: &Handle) -> Result<Option<i64>, Error> {
    let snapshot = snapshot(ctx)?;
    let plan = plan(&snapshot);
    launch_all(ctx, runtime, &plan.launches);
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
        let (its_ctx, its_runtime) = (ctx.clone(), runtime.clone());
        let retry = runtime.spawn_blocking(move || tick(&its_ctx, &its_runtime)).await;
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
