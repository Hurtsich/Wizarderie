//! What a stop left open (plan §8.6, §9.5), and what the days pile up.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use serde_json::json;
use wzdr_core::error::Error;
use wzdr_core::model::{EndCause, Run, RunId, Usage};
use wzdr_store::RunEnding;

use crate::ctx::{Ctx, create_dir};
use crate::supervisor::{clean_run_dir, signal_group};

const DAY_MS: i64 = 86_400_000;
/// Daily backups kept.
const BACKUPS: usize = 14;
const DAILY: &str = "wzdr-daily-";

/// Closes every run the database holds open, `stopped` / `server_shutdown`: a run is never adopted,
/// the server that read its pipes is gone. Returns their ids.
pub(crate) fn recover(ctx: &Ctx) -> Result<Vec<RunId>, Error> {
    let mut closed = Vec::new();
    for run in ctx.store.runs(None, true)? {
        let run_dir = ctx.run_dir(run.id);
        kill_survivor(&run_dir);
        let head_sha = head_of(ctx, &run);
        clean_run_dir(&run_dir);
        let ending = RunEnding {
            cause: EndCause::ServerShutdown,
            note: None,
            verify: None,
            reset_at: None,
            head_sha,
            usage: Usage::default(),
        };
        ctx.store.end_run(run.id, &ending, ctx.now())?;
        closed.push(run.id);
    }
    closed.sort_unstable();
    discard_reviews(ctx)?;
    ctx.store.note_system("server.recovered", json!({"runs": closed}), ctx.now())?;
    Ok(closed)
}

fn head_of(ctx: &Ctx, run: &Run) -> Option<String> {
    let card = ctx.store.card(run.card_id).ok()?;
    let project = ctx.project_of(&card).ok()?;
    ctx.repo(&project).ok()?.tip(card.id).ok()?
}

/// macOS has no `--die-with-parent`, and a run without a sandbox has none either: the group the run
/// started is killed, when the process of that id still is the one that started.
fn kill_survivor(run_dir: &Path) {
    let Ok(identity) = fs::read_to_string(run_dir.join("pid")) else { return };
    let Some((pid, started)) = identity.trim().split_once(' ') else { return };
    let Ok(pid) = pid.parse::<i32>() else { return };
    if start_time(pid).as_deref() == Some(started) {
        signal_group(pid, libc::SIGKILL);
    }
}

/// What tells a process from a later one of the same id.
pub(crate) fn start_time(pid: i32) -> Option<String> {
    if cfg!(target_os = "linux") {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // The name of the program, in brackets, may hold spaces: the fields count from its end.
        let (_, fields) = stat.rsplit_once(')')?;
        fields.split_whitespace().nth(19).map(str::to_owned)
    } else {
        let pid = pid.to_string();
        let out = std::process::Command::new("ps").args(["-o", "lstart=", "-p", &pid]).output();
        let out = out.ok().filter(|o| o.status.success())?;
        Some(String::from_utf8_lossy(&out.stdout).split_whitespace().collect::<Vec<_>>().join("_"))
    }
}

/// The review worktrees left behind: every run is closed by now. A folder is named after its card,
/// or after its run when an earlier version made it.
fn discard_reviews(ctx: &Ctx) -> Result<(), Error> {
    let Ok(entries) = fs::read_dir(ctx.home.join("review")) else { return Ok(()) };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some((kind, id)) = name.to_str().and_then(|n| n.split_once('-')) else { continue };
        let Ok(id) = id.parse::<i64>() else { continue };
        let card = match kind {
            "review" => id,
            "run" => match ctx.store.run(id) {
                Ok(run) => run.card_id,
                Err(_) => continue,
            },
            _ => continue,
        };
        // A card the board does not know (a restored backup) holds nothing back.
        let Ok(card) = ctx.store.card(card) else { continue };
        let repo = ctx.project_of(&card).and_then(|project| ctx.repo(&project));
        match repo {
            Ok(repo) => {
                if let Err(error) = repo.discard(&entry.path()) {
                    tracing::warn!("a review's worktree stays: {error}");
                }
            }
            Err(error) => tracing::warn!("a review's worktree stays: {error}"),
        }
    }
    Ok(())
}

/// A backup a day, the last 14 kept, and no run folder older than `runs.keep_days`.
pub(crate) fn housekeeping(ctx: &Ctx) -> Result<(), Error> {
    let now = ctx.now();
    let backups = ctx.home.join("backups");
    create_dir(&backups)?;
    let mut daily: Vec<i64> = fs::read_dir(&backups)
        .map_err(|e| Error::Internal(format!("cannot read {}: {e}", backups.display())))?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.strip_prefix(DAILY)?.strip_suffix(".db")?.parse().ok()
        })
        .collect();
    daily.sort_unstable();
    if daily.last().is_none_or(|last| now - last >= DAY_MS) {
        ctx.store.backup(&backups.join(format!("{DAILY}{now}.db")))?;
        daily.push(now);
    }
    for old in daily.iter().rev().skip(BACKUPS) {
        let _ = fs::remove_file(backups.join(format!("{DAILY}{old}.db")));
    }
    remove_old_runs(ctx)
}

fn remove_old_runs(ctx: &Ctx) -> Result<(), Error> {
    let keep = i64::from(ctx.store.settings()?.keep_days) * DAY_MS;
    let Ok(entries) = fs::read_dir(ctx.home.join("runs")) else { return Ok(()) };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|n| n.parse::<RunId>().ok()) else { continue };
        let old = match ctx.store.run(id) {
            Ok(run) => run.ended_at.is_some_and(|at| ctx.now() - at > keep),
            // A folder of no run the database knows goes by its own age.
            Err(Error::NotFound(_)) => older_than(&entry.path(), keep),
            Err(error) => return Err(error),
        };
        if old {
            clean_run_dir(&entry.path());
            if let Err(error) = fs::remove_dir_all(entry.path()) {
                tracing::warn!("{} stays: {error}", entry.path().display());
            }
        }
    }
    Ok(())
}

fn older_than(path: &Path, millis: i64) -> bool {
    let age = fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok());
    age.is_some_and(|age| age > Duration::from_millis(millis.unsigned_abs()))
}
