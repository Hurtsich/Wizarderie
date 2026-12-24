//! The eight steps of a merge, in order, each ending the run with the cause of its row.
//!
//! Git runs on the host only at the repository's root and in a worktree the engine has just made.
//! Whether the author's worktree is clean is asked in a sandbox, and once the project's check has run
//! in the merge's worktree no git runs there again (plan §9.2).

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use tokio::runtime::Handle;
use wzdr_core::changes::Landed;
use wzdr_core::error::Error;
use wzdr_core::model::{Card, CauseClass, EndCause, MergeMode, Project, RunId, Usage, VerifyFacts};
use wzdr_core::transcript::{Action, Doing, Purpose};
use wzdr_git::{FfOutcome, GitMounts, RebaseOutcome, Repo};
use wzdr_sandbox::Backend;
use wzdr_store::{Claimed, RunEnding};

use super::{MAIN_MOVED_RETRIES, finish_interrupted, merge_dir, old_merge_dir, remove_merged};
use crate::ctx::{Ctx, lock};
use crate::forge;
use crate::spec::{SpecInput, sandbox_spec};
use crate::supervisor::{capture_sandboxed, clean_run_dir, run_sandboxed};

/// What git is given to say whether a worktree is clean.
const STATUS_SECS: u64 = 600;
/// The end of the check's output that goes back to the author.
const TAIL_LINES: usize = 40;
/// A return's note is a comment: its end must not be what the length limit cuts.
const TAIL_BYTES: u64 = 16_000;

/// A merge that stops short of its end. The note carries the facts alone - what a reader needs
/// beside the cause - and never the cause's own sentence: the comment on the card says the
/// sentence once, and a page says it in its own language.
struct Failure {
    cause: EndCause,
    note: String,
    /// The project's check that failed, when one did; no other failure has facts to carry.
    verify: Option<VerifyFacts>,
}

impl Failure {
    fn new(cause: EndCause) -> Failure {
        Failure { cause, note: String::new(), verify: None }
    }

    fn with(cause: EndCause, detail: impl std::fmt::Display) -> Failure {
        Failure { cause, note: detail.to_string(), verify: None }
    }
}

fn internal(error: impl std::fmt::Display) -> Failure {
    Failure::with(EndCause::Internal, error)
}

fn workspace(error: impl std::fmt::Display) -> Failure {
    Failure::with(EndCause::Workspace, error)
}

/// Merges the card of a claimed run, and ends the run.
pub(super) fn merge(ctx: &Ctx, claimed: &Claimed, handle: &Handle) {
    let (run, card) = (claimed.run.id, claimed.card.id);
    let repo = ctx.project_of(&claimed.card).and_then(|project| {
        let repo = ctx.repo(&project)?;
        Ok((project, repo))
    });
    let mut head_sha = None;
    let result = match &repo {
        Ok((project, repo)) => match project.merge_mode {
            MergeMode::Local => attempt(ctx, claimed, handle, project, repo, &mut head_sha),
            MergeMode::PullRequest => propose(ctx, claimed, handle, project, repo, &mut head_sha),
        },
        Err(error) => Err(workspace(error)),
    };
    // Whatever happened, the merge's worktree goes, and before the card does: the author's next run
    // finds nothing of this merge.
    if let Ok((_, repo)) = &repo
        && let Err(error) = repo.discard(&merge_dir(ctx, card))
    {
        tracing::warn!(run, "the merge's worktree stays: {error}");
    }
    let (cause, note, verify) = match result {
        Ok(cause) => (cause, None, None),
        Err(failure) => {
            let note = match failure.note.is_empty() {
                true => None,
                false => Some(failure.note),
            };
            (failure.cause, note, failure.verify)
        }
    };
    if cause.class() == CauseClass::Agent {
        let note = note.as_deref().unwrap_or_default();
        if let Err(error) = ctx.store.return_card(run, card, cause, note, ctx.now()) {
            tracing::warn!(run, "the card is not returned: {error}");
        }
    }
    if let Err(error) = finish_interrupted(ctx) {
        tracing::warn!(run, "the clean-up: {error}");
    }
    clean_run_dir(&ctx.run_dir(run));
    let ending =
        RunEnding { cause, note, verify, reset_at: None, head_sha, usage: Usage::default() };
    if let Err(error) = ctx.store.end_run(run, &ending, ctx.now()) {
        tracing::error!(run, "the run's end is not recorded: {error}");
    }
}

fn attempt(
    ctx: &Ctx,
    claimed: &Claimed,
    handle: &Handle,
    project: &Project,
    repo: &Repo,
    head_sha: &mut Option<String>,
) -> Result<EndCause, Failure> {
    let (run, card) = (claimed.run.id, &claimed.card);
    let merge_at = merge_dir(ctx, card.id);
    let Some(validated) = validated(ctx, claimed, handle, project, repo, head_sha)? else {
        return nothing_to_merge(ctx, run, card, project, repo);
    };

    let mut retries = 0;
    let (landed, files) = loop {
        // 4. The rebase, in a worktree of the engine's own.
        let expected = repo.main_sha().map_err(workspace)?;
        let tree = repo.detach(&merge_at, &validated).map_err(workspace)?;
        let tip = match repo.rebase(&tree).map_err(workspace)? {
            RebaseOutcome::Rebased { tip } => tip,
            RebaseOutcome::Conflict { files } => {
                return Err(Failure::with(EndCause::RebaseConflict, files.join("\n")));
            }
        };
        // 5. The project's check. From here on, no git runs in that folder.
        if let Some(command) = &project.verify_cmd {
            check(ctx, handle, project, card, run, repo, command)?;
        }
        // 6. The objects, into the repository's own store.
        repo.import(&tip).map_err(internal)?;
        still_wanted(ctx, run, card)?;
        // 7. The main branch.
        match repo.fast_forward(&tip, &expected).map_err(workspace)? {
            FfOutcome::Advanced { sha } => {
                let files = repo.changed_files(&expected, &sha).unwrap_or_else(|error| {
                    tracing::warn!(run, "the merged files are not listed: {error}");
                    Vec::new()
                });
                break (Landed { base: Some(expected), sha }, files);
            }
            FfOutcome::MainDirty { files } => {
                return Err(Failure::with(EndCause::Workspace, files.join("\n")));
            }
            FfOutcome::MainMoved if retries < MAIN_MOVED_RETRIES => retries += 1,
            FfOutcome::MainMoved => return Err(Failure::new(EndCause::MainMoved)),
        }
    };

    // 8. The main branch holds the card: nothing fails the run any more.
    if let Err(error) = repo.discard(&merge_at) {
        tracing::warn!(run, "the merge's worktree stays: {error}");
    }
    match ctx.store.mark_landed(run, card.id, &landed, &files, ctx.now()) {
        Ok(marked) => clean_up(ctx, repo, project, &marked, run),
        Err(error) => tracing::error!(run, "the merge is not recorded: {error}"),
    }
    Ok(EndCause::Merged)
}

/// Steps 1 to 3, the same in both modes: the validated commit, or none when the card has nothing to
/// merge and may be closed.
fn validated(
    ctx: &Ctx,
    claimed: &Claimed,
    handle: &Handle,
    project: &Project,
    repo: &Repo,
    head_sha: &mut Option<String>,
) -> Result<Option<String>, Failure> {
    let (run, card) = (claimed.run.id, &claimed.card);
    let ws = repo.workspace(card.id, &ctx.objects_root());
    // One that a crash of an earlier version left may hold the name the author's admin folder is to
    // have.
    repo.discard(&old_merge_dir(ctx, card.id)).map_err(workspace)?;

    // 1. Nothing to merge, and no worktree that could hold anything.
    *head_sha = repo.tip(card.id).map_err(workspace)?;
    let empty = repo.ahead(card.id).map_err(workspace)?.unwrap_or(0) == 0;
    if empty && !ws.path.exists() {
        return Ok(None);
    }
    if let Backend::Unavailable { detail } = ctx.backend() {
        return Err(Failure::with(EndCause::SandboxUnavailable, detail));
    }

    // 2. The author's worktree is clean: also before a card with nothing ahead is cleaned, since
    // uncommitted work is never removed. Made again if it is gone, and the links an agent can
    // rewrite put back: git then looks at the card's work.
    repo.prepare(&ws).map_err(workspace)?;
    let clean = handle.block_on(clean(ctx, repo, project, card, run));
    if !clean.map_err(workspace)? {
        return Err(match empty {
            true => Failure::with(EndCause::DirtyWorktree, "nothing is committed on the branch"),
            false => Failure::new(EndCause::DirtyWorktree),
        });
    }
    if empty {
        return Ok(None);
    }

    // 3. The branch is the one that was validated.
    if *head_sha != card.validated_sha {
        let said = |sha: &Option<String>| sha.clone().unwrap_or_default();
        let detail = format!("{} -> {}", said(&card.validated_sha), said(head_sha));
        return Err(Failure::with(EndCause::ShaMismatch, detail));
    }
    Ok(Some(card.validated_sha.clone().unwrap_or_default()))
}

/// A merge of a project that merges by pull request: the same steps up to the project's check, on a
/// main branch that first followed the remote's, then a branch pushed and a pull request opened in
/// place of the fast-forward.
fn propose(
    ctx: &Ctx,
    claimed: &Claimed,
    handle: &Handle,
    project: &Project,
    repo: &Repo,
    head_sha: &mut Option<String>,
) -> Result<EndCause, Failure> {
    let (run, card) = (claimed.run.id, &claimed.card);
    let program = ctx
        .forge
        .program(&ctx.config, &ctx.host.path)
        .map_err(|problem| put_off(ctx, card, problem))?;
    let address = repo
        .remote_address(forge::REMOTE)
        .map_err(workspace)?
        .ok_or_else(|| put_off(ctx, card, no_remote()))?;
    if let Some(commits) = repo.unpushed(forge::REMOTE).map_err(workspace)?
        && commits > 0
    {
        return Err(put_off(ctx, card, unpushed(commits)));
    }
    match repo.follow_remote_main(forge::REMOTE) {
        Ok(FfOutcome::Advanced { .. }) => {}
        Ok(FfOutcome::MainDirty { files }) => {
            let detail = format!("files in the way of the main branch: {}", files.join(", "));
            return Err(put_off(ctx, card, detail));
        }
        Ok(FfOutcome::MainMoved) => {
            let commits = repo.unpushed(forge::REMOTE).map_err(workspace)?.unwrap_or(0);
            return Err(put_off(ctx, card, unpushed(commits)));
        }
        Err(error) => return Err(put_off(ctx, card, error.to_string())),
    }

    let Some(validated) = validated(ctx, claimed, handle, project, repo, head_sha)? else {
        return nothing_to_merge(ctx, run, card, project, repo);
    };
    let merge_at = merge_dir(ctx, card.id);
    let tree = repo.detach(&merge_at, &validated).map_err(workspace)?;
    let tip = match repo.rebase_reproducible(&tree).map_err(workspace)? {
        RebaseOutcome::Rebased { tip } => tip,
        RebaseOutcome::Conflict { files } => {
            return Err(Failure::with(EndCause::RebaseConflict, files.join("\n")));
        }
    };
    // Everything the card holds is in the main branch already: there is nothing to propose.
    if tip == repo.main_sha().map_err(workspace)? {
        repo.discard(&merge_at).map_err(workspace)?;
        return nothing_to_merge(ctx, run, card, project, repo);
    }
    if let Some(command) = &project.verify_cmd {
        check(ctx, handle, project, card, run, repo, command)?;
    }
    // Refuses a damaged object before anything leaves the machine.
    repo.import(&tip).map_err(internal)?;
    still_wanted(ctx, run, card)?;
    let branch = format!("card/{}-{}", card.id, tip.get(..8).unwrap_or(&tip));
    if let Err(error) = repo.push_branch(forge::REMOTE, &tip, &branch) {
        let said = error.to_string();
        // Refused by the forge: a try again changes nothing.
        return Err(match said.contains("[rejected]") || said.contains("[remote rejected]") {
            true => workspace(said),
            false => put_off(ctx, card, said),
        });
    }
    let body = format!("{}\n\nOpened by wzdr for card {}.\n", card.description, card.id);
    let url = forge::open(
        &program,
        &forge::without_user(&address),
        &project.main_branch,
        &branch,
        &card.title,
        &body,
    )
    .map_err(|error| put_off(ctx, card, error))?;
    ctx.store.set_pull_request(run, card.id, &url, ctx.now()).map_err(internal)?;
    Ok(EndCause::PullRequestOpened)
}

/// A run that ends with nothing charged to the card, which is tried again after one period.
fn put_off(ctx: &Ctx, card: &Card, detail: String) -> Failure {
    let line = detail.lines().next().unwrap_or_default();
    ctx.forge.hold(card.id, line);
    Failure::with(EndCause::ForgeUnavailable, detail)
}

pub(crate) fn no_remote() -> String {
    "the project merges by pull request and its repository has no remote `origin`".to_owned()
}

pub(crate) fn unpushed(commits: u32) -> String {
    format!("the main branch holds {commits} commit(s) that `origin` lacks: push them")
}

/// The end of a card with nothing ahead of the main branch and nothing uncommitted.
fn nothing_to_merge(
    ctx: &Ctx,
    run: RunId,
    card: &Card,
    project: &Project,
    repo: &Repo,
) -> Result<EndCause, Failure> {
    let marked = ctx.store.mark_merged(run, card.id, "", &[], ctx.now()).map_err(internal)?;
    clean_up(ctx, repo, project, &marked, run);
    Ok(EndCause::NothingToMerge)
}

/// A card reopened while it was merging is not marked, and keeps its worktree and branch. The
/// worktree was clean at step 2; what appeared in it since is looked for again.
fn clean_up(ctx: &Ctx, repo: &Repo, project: &Project, card: &Card, run: RunId) {
    if card.merged_sha.is_some()
        && let Err(error) = remove_merged(ctx, repo, project, card, run)
    {
        tracing::warn!(card = card.id, "the clean-up is left for later: {error}");
    }
}

fn stop_cause(ctx: &Ctx, run: RunId) -> EndCause {
    let told = lock(&ctx.live).get(&run).and_then(|live| live.stop_cause.get().copied());
    told.unwrap_or(EndCause::ServerShutdown)
}

/// The last look before the main branch moves: nobody told the run to stop, and the card is still
/// the one that was validated.
fn still_wanted(ctx: &Ctx, run: RunId, claimed: &Card) -> Result<(), Failure> {
    if lock(&ctx.live).get(&run).is_some_and(|live| *live.stop.borrow()) {
        return Err(Failure::new(stop_cause(ctx, run)));
    }
    let card = ctx.store.card(claimed.id).map_err(internal)?;
    // Reopening clears the validated commit.
    if card.validated_sha != claimed.validated_sha {
        return Err(Failure::new(EndCause::Recalled));
    }
    Ok(())
}

/// Whether the card's worktree has nothing uncommitted, asked of git in a sandbox.
pub(super) async fn clean(
    ctx: &Ctx,
    repo: &Repo,
    project: &Project,
    card: &Card,
    run: RunId,
) -> Result<bool, Error> {
    let ws = repo.workspace(card.id, &ctx.objects_root());
    let mut git = repo.work_mounts(&ws, "merge");
    // `status` refreshes the index: its admin folder is all it writes.
    git.read_write = vec![ws.admin.clone()];
    let input = SpecInput {
        project,
        card,
        run,
        workdir: &ws.path,
        git: &git,
        network: false,
        needs: None,
        env: &[],
    };
    let spec = sandbox_spec(ctx, &input)?;
    let args = repo.status_args();
    let (exit, said) = capture_sandboxed(ctx, &spec, Path::new("git"), &args, STATUS_SECS).await?;
    if exit.code != Some(0) {
        return Err(Error::Internal(format!("git status in the sandbox ended with {exit:?}")));
    }
    Ok(said.trim().is_empty())
}

/// Runs the project's check command on the rebased branch, sandboxed: the merge's worktree is all it
/// can write of the repository, and it holds no git path that can be written.
fn check(
    ctx: &Ctx,
    handle: &Handle,
    project: &Project,
    card: &Card,
    run: RunId,
    repo: &Repo,
    command: &str,
) -> Result<(), Failure> {
    // The cards' stores: a rebase that rewrote nothing leaves the commits only there.
    let git = GitMounts {
        read_only: vec![repo.root().to_owned(), ctx.objects_root()],
        read_write: Vec::new(),
        env: Vec::new(),
    };
    let input = SpecInput {
        project,
        card,
        run,
        workdir: &merge_dir(ctx, card.id),
        git: &git,
        network: true,
        needs: None,
        env: &[],
    };
    let spec = sandbox_spec(ctx, &input).map_err(workspace)?;
    let max = ctx.store.settings().map_err(internal)?.verify_max_secs;
    let log = ctx.run_dir(run).join("log.jsonl");
    // A second attempt appends to the same log: its output starts here.
    let from = fs::metadata(&log).map(|meta| meta.len()).unwrap_or(0);
    let args = ["-c".to_owned(), command.to_owned()];
    let stop = ctx.stop_signal(run);
    if let Some(live) = lock(&ctx.live).get_mut(&run) {
        let action = Action::Runs {
            command: command.to_owned(),
            about: None,
            purpose: Some(Purpose::Tests),
        };
        live.does(Doing::Does { action }, ctx.now());
    }
    let ran = run_sandboxed(ctx, Some(&spec), Path::new("sh"), &args, &log, max, stop);
    let finished = handle.block_on(ran).map_err(internal)?;
    if finished.stopped {
        return Err(Failure::new(stop_cause(ctx, run)));
    }
    if finished.timed_out {
        return Err(Failure::new(EndCause::Timeout));
    }
    if finished.exit.code != Some(0) {
        // What the author and the page both need: the command, the code it ended with, and the end
        // of what it said. The note is the same as lines an agent reads; the facts are the same as
        // data, for a page that says them in its own language.
        let output = tail(&log, from);
        let facts = VerifyFacts {
            command: command.to_owned(),
            exit_code: finished.exit.code,
            output: output.clone(),
        };
        let code = finished.exit.code.map(|code| code.to_string()).unwrap_or_else(|| "none".into());
        let said = if output.trim().is_empty() { "(no output)".to_owned() } else { output };
        return Err(Failure {
            cause: EndCause::VerifyFailed,
            note: format!("command: {command}\nexit: {code}\noutput:\n{said}"),
            verify: Some(facts),
        });
    }
    Ok(())
}

/// The last lines of what was written in `log` since `from`.
fn tail(log: &Path, from: u64) -> String {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = File::open(log)?;
        let end = file.metadata()?.len();
        file.seek(SeekFrom::Start(from.max(end.saturating_sub(TAIL_BYTES))))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let text = String::from_utf8_lossy(&read().unwrap_or_default()).into_owned();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}
