//! The merge queue (plan §9.4): a validated card is rebased on the main branch in a worktree of the
//! engine's own, checked in a sandbox, and the main branch is advanced to what was checked. The steps
//! are in [`steps`]; here is how a merge run starts, and the clean-up that finishes what is left.

mod steps;
pub(crate) use steps::{no_remote, unpushed};

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::runtime::{Builder, Handle};
use wzdr_core::error::Error;
use wzdr_core::model::{Card, CardId, EndCause, Project, RunId, Usage};
use wzdr_git::{Repo, Workspace};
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
            verify: None,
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
/// (plan §9.5). A card with a run, and a card that is neither, is not touched, and no worktree goes
/// with work nobody committed — an archived card that keeps one says so, once (plan §14). Returns the cards something was removed of.
pub fn finish_interrupted(ctx: &Ctx) -> Result<Vec<CardId>, Error> {
    let _one = FINISHING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut finished = Vec::new();
    // Each project once for each of its repositories: what is left of a card is removed from its own.
    let mut checkouts = Vec::new();
    for project in ctx.store.projects()? {
        checkouts.extend(ctx.checkouts(&project)?);
    }
    for project in checkouts {
        let found = ctx.repo(&project).and_then(|repo| {
            let mut cards: BTreeSet<CardId> =
                repo.orphan_stores(&ctx.objects_root()).map_err(git_error)?.into_iter().collect();
            // `card-<n>` under `merge/` is what an earlier version made.
            for prefix in ["merge-", "card-"] {
                cards.extend(numbered(&ctx.home.join("merge"), prefix));
            }
            cards.extend(numbered(&repo.root().join(".worktrees"), "card-"));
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

/// The cards the folders `<prefix><n>` of `dir` are for.
fn numbered(dir: &Path, prefix: &str) -> Vec<CardId> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.strip_prefix(prefix)?.parse().ok())
        .collect()
}

/// Where the engine rebases and checks a card. Not `card-<n>`: git names a worktree's admin folder
/// after that last part and adds a number when it is taken, so card 5's merge would take card 51's.
fn merge_dir(ctx: &Ctx, card: CardId) -> PathBuf {
    ctx.home.join("merge").join(format!("merge-{card}"))
}

/// Where an earlier version did: what a crash left there holds an admin folder of a card.
fn old_merge_dir(ctx: &Ctx, card: CardId) -> PathBuf {
    ctx.home.join("merge").join(format!("card-{card}"))
}

fn finish_card(ctx: &Ctx, repo: &Repo, project: &Project, id: CardId) -> Result<bool, Error> {
    let card = match ctx.store.card(id) {
        Ok(card) => card,
        Err(Error::NotFound(_)) => return Ok(false),
        Err(error) => return Err(error),
    };
    // The stores of every project are in one folder, and so are those of its repositories: the card
    // is the business of the checkout it works in, and of no other.
    if card.project_id != project.id
        || ctx.project_of(&card)?.repo != project.repo
        || !ctx.store.runs(Some(id), true)?.is_empty()
    {
        return Ok(false);
    }
    let mut removed = false;
    for merge in [merge_dir(ctx, id), old_merge_dir(ctx, id)] {
        if merge.exists() {
            repo.discard(&merge).map_err(git_error)?;
            removed = true;
        }
    }
    let ws = repo.workspace(id, &ctx.objects_root());
    if card.merged_sha.is_some() {
        let Some(run) = last_run(ctx, id)? else { return Ok(removed) };
        let gone = remove_merged(ctx, repo, project, &card, run);
        clean_run_dir(&ctx.run_dir(run));
        return Ok(gone? || removed);
    }
    if card.archived_at.is_none() {
        return Ok(removed);
    }
    if !may_leave(ctx, repo, project, &card)? {
        // Said once for each archiving: the user is told, not left to find the folder.
        ctx.store.keep_archived_worktree(id, ctx.now())?;
        return Ok(removed);
    }
    // An archived card's branch stays, with its objects imported.
    if !cleaned(ctx, repo, &ws, false)? {
        return Ok(removed);
    }
    remove_card_state(ctx, id);
    Ok(true)
}

/// `Repo::cleanup`, a failure of which is said on the card. Returns whether it removed everything.
fn cleaned(ctx: &Ctx, repo: &Repo, ws: &Workspace, delete_branch: bool) -> Result<bool, Error> {
    let Err(error) = repo.cleanup(ws, delete_branch) else {
        return Ok(true);
    };
    tracing::warn!(card = ws.card, "not cleaned: {error}");
    ctx.store.cleanup_failed(ws.card, &error.to_string(), ctx.now())?;
    Ok(false)
}

/// Removes what each adapter keeps for the card (`Harness::card_state`), once the card cannot run
/// again. Only a folder under `<home>/harness` goes: any other path an adapter names is refused and
/// logged.
fn remove_card_state(ctx: &Ctx, card: CardId) {
    let base = ctx.home.join("harness");
    for id in ctx.harnesses.ids() {
        let Some(adapter) = ctx.harnesses.get(id) else { continue };
        let Some(path) = adapter.card_state(card, &ctx.host_for(id)) else { continue };
        let inside = path.starts_with(&base)
            && path != base
            && !path.components().any(|part| matches!(part, Component::ParentDir));
        if !inside {
            tracing::warn!(
                card,
                harness = id,
                "{} is not under the harness folder: left alone",
                path.display()
            );
            continue;
        }
        if let Err(error) = fs::remove_dir_all(&path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(card, harness = id, "{} stays: {error}", path.display());
        }
    }
}

/// Removes a merged card's worktree, store and branch, unless something is there that the merge did
/// not take, or that could not be looked at: then all of it stays, and the lead is told. `run` is
/// the one whose sandbox looks. Returns whether it was removed.
fn remove_merged(
    ctx: &Ctx,
    repo: &Repo,
    project: &Project,
    card: &Card,
    run: RunId,
) -> Result<bool, Error> {
    match took_everything(ctx, repo, project, card, run) {
        Ok(true) => {
            let ws = repo.workspace(card.id, &ctx.objects_root());
            if !cleaned(ctx, repo, &ws, true)? {
                return Ok(false);
            }
            remove_card_state(ctx, card.id);
            return Ok(true);
        }
        Ok(false) => {}
        Err(error) => tracing::warn!(card = card.id, "the worktree cannot be looked at: {error}"),
    }
    ctx.store.keep_worktree(run, card.id, ctx.now())?;
    Ok(false)
}

/// Whether removing a merged card's worktree and branch loses nothing: the branch has no commit the
/// merge did not take, and git, run in a sandbox, finds the worktree clean.
fn took_everything(
    ctx: &Ctx,
    repo: &Repo,
    project: &Project,
    card: &Card,
    run: RunId,
) -> Result<bool, Error> {
    let tip = repo.tip(card.id).map_err(git_error)?;
    if tip.is_some()
        && tip != card.validated_sha
        && repo.ahead(card.id).map_err(git_error)? != Some(0)
    {
        return Ok(false);
    }
    let ws = repo.workspace(card.id, &ctx.objects_root());
    if !ws.path.exists() {
        return Ok(true);
    }
    // The links an agent can rewrite are put back: git then looks at the card's work.
    repo.prepare(&ws).map_err(git_error)?;
    looks_clean(ctx, repo, project, card, run)
}

fn last_run(ctx: &Ctx, card: CardId) -> Result<Option<RunId>, Error> {
    Ok(ctx.store.runs(Some(card), false)?.first().map(|run| run.id))
}

/// Whether an archived card's worktree holds nothing that would be lost with it: it is gone, or git,
/// run in a sandbox, finds it clean. A card with no run to look from, and a look that fails, say no.
fn may_leave(ctx: &Ctx, repo: &Repo, project: &Project, card: &Card) -> Result<bool, Error> {
    let ws = repo.workspace(card.id, &ctx.objects_root());
    if !ws.path.exists() {
        return Ok(true);
    }
    let Some(run) = last_run(ctx, card.id)? else {
        return Ok(false);
    };
    let clean = looks_clean(ctx, repo, project, card, run);
    clean_run_dir(&ctx.run_dir(run));
    // A look that could not run leaves the worktree, as for a merged card (`remove_merged`).
    Ok(clean.unwrap_or_else(|error| {
        tracing::warn!(card = card.id, "the worktree cannot be looked at: {error}");
        false
    }))
}

/// [`steps::clean`], for a caller that waits on no runtime of its own.
fn looks_clean(
    ctx: &Ctx,
    repo: &Repo,
    project: &Project,
    card: &Card,
    run: RunId,
) -> Result<bool, Error> {
    on_a_runtime(|runtime| runtime.block_on(steps::clean(ctx, repo, project, card, run)))?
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
