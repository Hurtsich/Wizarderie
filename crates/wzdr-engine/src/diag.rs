//! What the diagnostic looks at (plan I4 §8.5): gathered here, judged by `wzdr_core::ops::diagnostic`.
//! It writes nothing and starts no harness: the harnesses are as the engine last probed them.

use std::fs;
use std::path::Path;

use wzdr_core::error::Error;
use wzdr_core::ops::{DiagFacts, RepoFact, SkillFact};
use wzdr_store::SCHEMA_VERSION;

use crate::EngineHandle;
use crate::ctx::Ctx;
use crate::skills::{self, MAX_SKILL_BYTES};

/// The database file, as `Store::open` is given it.
const DATABASE: &str = "wzdr.db";

/// The facts of this moment. `version`, `started_at` and `tick_ms` belong to the handle, not to the
/// context: the handle fills them in (`EnginePort::diag_facts`).
pub(crate) fn facts(ctx: &Ctx, lead_present: bool, lead_armed: bool) -> Result<DiagFacts, Error> {
    let status = EngineHandle::status_of(ctx);
    let settings = ctx.store.settings()?;
    Ok(DiagFacts {
        now: ctx.now(),
        version: String::new(),
        schema: SCHEMA_VERSION,
        started_at: 0,
        db_bytes: size(&ctx.home.join(DATABASE)),
        wal_bytes: size(&ctx.home.join(format!("{DATABASE}-wal"))),
        first_event_at: ctx.store.first_event_at()?,
        last_backup_at: last_backup(&ctx.home.join("backups")),
        paused: settings.paused,
        last_tick_at: ctx.ticked_at(),
        tick_ms: 0,
        sandbox_backend: status.sandbox_backend,
        sandbox: status.sandbox,
        git: wzdr_git::version(),
        repos: repos(ctx)?,
        harnesses: status.harnesses,
        roles: ctx.store.roles()?,
        skills: skills::listing(&ctx.home)?
            .into_iter()
            .map(|skill| SkillFact {
                oversize: skill.bytes > MAX_SKILL_BYTES,
                name: skill.name,
                edited: skill.edited,
                newer: skill.newer,
            })
            .collect(),
        lead_present,
        lead_armed,
    })
}

/// A file's size; 0 when it is not there (a database not yet in write-ahead mode has no `-wal`).
fn size(path: &Path) -> u64 {
    fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

/// When the newest file of `folder` was written, by the disk; none when there is none.
fn last_backup(folder: &Path) -> Option<i64> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            let since = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
            i64::try_from(since.as_millis()).ok()
        })
        .max()
}

/// Each repository of each project that is not archived, opened as the dispatcher opens it.
fn repos(ctx: &Ctx) -> Result<Vec<RepoFact>, Error> {
    let mut facts = Vec::new();
    for project in ctx.store.projects()?.into_iter().filter(|p| p.archived_at.is_none()) {
        let names: Vec<Option<String>> = std::iter::once(None)
            .chain(ctx.store.repos(&project.slug)?.into_iter().map(|r| Some(r.name)))
            .collect();
        // `checkouts` gives the project's own first, then each repository more in the store's order.
        for (name, checkout) in names.into_iter().zip(ctx.checkouts(&project)?) {
            facts.push(RepoFact {
                project: project.slug.clone(),
                name,
                path: checkout.repo.clone(),
                problem: ctx.repo(&checkout).err().map(|error| error.to_string()),
            });
        }
    }
    Ok(facts)
}
