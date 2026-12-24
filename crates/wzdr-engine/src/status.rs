//! What a card's worktree holds uncommitted, asked of git in a sandbox: the host's git never enters
//! a folder an agent writes. Asked when an agent hands its card over, and again by the merge.

use std::path::{Path, PathBuf};

use wzdr_core::error::Error;
use wzdr_core::model::{Card, Project, RunId};
use wzdr_git::Repo;

use crate::ctx::Ctx;
use crate::spec::{SpecInput, sandbox_spec};
use crate::supervisor::capture_sandboxed;

/// The lines of `git status --porcelain`, none for a clean worktree. `tmp` is the sandbox's `/tmp`:
/// its parent takes the wrapper's files, so it must not be that of a session that is running.
///
/// The merge asks after it put the worktree's links back. A handover must not write under a session
/// that runs: with `apart`, `git` reads a folder made there instead ([`Repo::status_dir`]).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn uncommitted(
    ctx: &Ctx,
    repo: &Repo,
    project: &Project,
    card: &Card,
    run: RunId,
    role: &str,
    tmp: PathBuf,
    max_secs: u64,
    apart: Option<PathBuf>,
) -> Result<Vec<String>, Error> {
    let ws = repo.workspace(card.id, &ctx.objects_root());
    let mut git = repo.work_mounts(&ws, role);
    // `status` refreshes the index: its git folder is all it writes.
    let (folder, env) = match apart {
        Some(at) => {
            let env = repo.status_dir(&ws, &at).map_err(crate::ctx::git_error)?;
            (at, env)
        }
        None => (ws.admin.clone(), Vec::new()),
    };
    git.read_write = vec![folder];
    let input = SpecInput {
        project,
        card,
        run,
        workdir: &ws.path,
        git: &git,
        network: false,
        needs: None,
        env: &env,
    };
    let mut spec = sandbox_spec(ctx, &input)?;
    crate::ctx::create_dir(&tmp)?;
    spec.tmp = tmp;
    let args = repo.status_args();
    let (exit, said) = capture_sandboxed(ctx, &spec, Path::new("git"), &args, max_secs).await?;
    if exit.code != Some(0) {
        return Err(Error::Internal(format!("git status in the sandbox ended with {exit:?}")));
    }
    Ok(said.lines().filter(|line| !line.trim().is_empty()).map(str::to_owned).collect())
}
