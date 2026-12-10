//! The merge queue (plan §9.4): a validated card is rebased on the main branch in a worktree of the
//! engine's own, checked in a sandbox, and the main branch is advanced to what was checked. The steps
//! are in [`steps`]; here is how a merge run starts, and the clean-up that finishes what is left.

mod steps;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::runtime::{Builder, Handle};
use wzdr_core::error::Error;
use wzdr_core::model::{Card, CardId, EndCause, Project, Usage};
use wzdr_git::Repo;
use wzdr_store::{Claimed, RunEnding};

use crate::ctx::{Ctx, git_error};
use crate::supervisor::clean_run_dir;

/// How many times a merge starts over when the main branch moved while it was being checked.
pub const MAIN_MOVED_RETRIES: u32 = 1;

/// One clean-up at a time: two merges may end together.
static FINISHING: Mutex<()> = Mutex::new(());

pub async fn run(ctx: Arc<Ctx>, claimed: Claimed) {
    let run = claimed.run.id;
    let handle = Handle::current();
    let its_ctx = ctx.clone();
    // Git and the store block: the merge has a thread of its own, which waits there for the sandbox.
    let task = tokio::task::spawn_blocking(move || steps::merge(&its_ctx, &claimed, &handle));
    if let Err(error) = task.await {
        tracing::error!(run, "the merge stopped: {error}");
        let ending = RunEnding {
            cause: EndCause::Internal,
            note: Some(format!("the merge stopped: {error}")),
            reset_at: None,
            head_sha: None,
            usage: Usage::default(),
        };
        clean_run_dir(&ctx.run_dir(run));
        if let Err(error) = ctx.store.end_run(run, &ending, ctx.now()) {
            tracing::error!(run, "{error}");
        }
    }
}

/// Removes what is left of the cards that are merged or archived, and of the merges that are over
/// (plan §9.5). A card with a run, and a card that is neither, is not touched. Returns the cards
/// something was removed of.
pub fn finish_interrupted(ctx: &Ctx) -> Result<Vec<CardId>, Error> {
    let _one = FINISHING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut finished = Vec::new();
    for project in ctx.store.projects()? {
        let found = ctx.repo(&project).and_then(|repo| {
            let mut cards: BTreeSet<CardId> =
                repo.orphan_stores(&ctx.objects_root()).map_err(git_error)?.into_iter().collect();
            cards.extend(numbered(&ctx.home.join("merge")));
            cards.extend(numbered(&repo.root().join(".worktrees")));
            Ok((repo, cards))
        });
        let (repo, cards) = match found {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!(project = project.slug, "not cleaned: {error}");
                continue;
            }
        };
        for id in cards {
            match finish_card(ctx, &repo, &project, id) {
                Ok(true) => finished.push(id),
                Ok(false) => {}
                Err(error) => tracing::warn!(card = id, "not cleaned: {error}"),
            }
        }
    }
    Ok(finished)
}

/// The cards the folders `card-<n>` of `dir` are for.
fn numbered(dir: &Path) -> Vec<CardId> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.strip_prefix("card-")?.parse().ok())
        .collect()
}

/// Where the engine rebases and checks a card.
fn merge_dir(ctx: &Ctx, card: CardId) -> PathBuf {
    ctx.home.join("merge").join(format!("card-{card}"))
}

fn finish_card(ctx: &Ctx, repo: &Repo, project: &Project, id: CardId) -> Result<bool, Error> {
    let card = match ctx.store.card(id) {
        Ok(card) => card,
        Err(Error::NotFound(_)) => return Ok(false),
        Err(error) => return Err(error),
    };
    // The stores of every project are in one folder.
    if card.project_id != project.id || !ctx.store.runs(Some(id), true)?.is_empty() {
        return Ok(false);
    }
    let mut removed = false;
    let merge = merge_dir(ctx, id);
    if merge.exists() {
        repo.discard(&merge).map_err(git_error)?;
        removed = true;
    }
    let ws = repo.workspace(id, &ctx.objects_root());
    let merged = card.merged_sha.is_some();
    if !merged && (card.archived_at.is_none() || !may_leave(ctx, repo, project, &card)?) {
        return Ok(removed);
    }
    // A merged card's branch goes; an archived one's stays, with its objects imported.
    repo.cleanup(&ws, merged).map_err(git_error)?;
    Ok(true)
}

/// Whether an archived card's worktree holds nothing that would be lost with it: it is gone, or git,
/// run in a sandbox, finds it clean.
fn may_leave(ctx: &Ctx, repo: &Repo, project: &Project, card: &Card) -> Result<bool, Error> {
    let ws = repo.workspace(card.id, &ctx.objects_root());
    if !ws.path.exists() {
        return Ok(true);
    }
    let Some(run) = ctx.store.runs(Some(card.id), false)?.first().map(|run| run.id) else {
        return Ok(false);
    };
    let clean =
        on_a_runtime(|runtime| runtime.block_on(steps::clean(ctx, repo, project, card, run)));
    clean_run_dir(&ctx.run_dir(run));
    clean?
}

/// Runs `work` on a thread of its own, with a runtime of its own: the caller may be on one already.
fn on_a_runtime<T: Send>(
    work: impl FnOnce(&tokio::runtime::Runtime) -> T + Send,
) -> Result<T, Error> {
    let failed = |e: &dyn std::fmt::Display| Error::Internal(format!("no runtime: {e}"));
    std::thread::scope(|scope| {
        let thread = scope.spawn(|| {
            let runtime = Builder::new_current_thread().enable_all().build();
            runtime.map(|runtime| work(&runtime)).map_err(|e| failed(&e))
        });
        thread.join().map_err(|_| failed(&"its thread panicked"))?
    })
}
