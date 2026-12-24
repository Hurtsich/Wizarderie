//! What a card changes, read from its repository for a page. The host's git reads two commits: it
//! never enters the card's worktree, so what an agent left uncommitted is not told here.

use wzdr_core::changes::{
    CardChanges, ChangeCommit, ChangeKind, ChangeSet, ChangedFile, FileLines, Landed, LineHunk,
};
use wzdr_core::error::Error;
use wzdr_core::model::{CardId, RunKind};
use wzdr_git::{FileState, GitError, Patch, Repo};

use crate::ctx::Ctx;

/// Which two commits tell a card's work, or why none do.
enum Range {
    Between { base: String, head: String, landed: bool, last_only: bool },
    Not(CardChanges),
}

pub(crate) fn card_changes(ctx: &Ctx, id: CardId) -> Result<CardChanges, Error> {
    read(ctx, id, |repo, range| {
        let (base, head, landed, last_only) = match range {
            Range::Between { base, head, landed, last_only } => (base, head, landed, last_only),
            Range::Not(state) => return Ok(state),
        };
        let set = told(repo.changes(&base, &head)?);
        Ok(match landed {
            true => CardChanges::Merged { last_only, set },
            false => CardChanges::Branch(set),
        })
    })
    .map(|read| read.unwrap_or_else(|detail| CardChanges::Unreadable { detail }))
}

pub(crate) fn file_lines(
    ctx: &Ctx,
    id: CardId,
    path: &str,
    from: Option<&str>,
) -> Result<FileLines, Error> {
    let refused = |name: &str| name.is_empty() || name.contains('\0');
    if refused(path) || from.is_some_and(refused) {
        return Err(Error::Invalid("the path of the file is not one".into()));
    }
    // The commits are read again, never taken from the request: they are arguments of git.
    let lines = read(ctx, id, |repo, range| {
        let Range::Between { base, head, .. } = range else { return Ok(FileLines::Absent) };
        Ok(match repo.patch(&base, &head, path, from)? {
            Patch::Lines { hunks, cut } => FileLines::Lines {
                cut,
                hunks: hunks
                    .into_iter()
                    .map(|hunk| LineHunk {
                        old_start: hunk.old_start,
                        new_start: hunk.new_start,
                        heading: hunk.heading,
                        lines: hunk.lines,
                    })
                    .collect(),
            },
            Patch::Binary => FileLines::Binary,
            Patch::NoLine => FileLines::NoLine,
            Patch::Unchanged => FileLines::Absent,
        })
    })?;
    lines.map_err(Error::Internal)
}

/// Opens the card's repository, finds its two commits and asks `what` of them. The inner error is
/// what git said.
fn read<T>(
    ctx: &Ctx,
    id: CardId,
    what: impl FnOnce(&Repo, Range) -> Result<T, GitError>,
) -> Result<Result<T, String>, Error> {
    let card = ctx.store.card(id)?;
    let project = ctx.project_of(&card)?;
    let landed = ctx.store.landed(id)?;
    let worked = ctx.store.runs(Some(id), false)?.iter().any(|run| run.kind == RunKind::Work);
    let asked = || -> Result<T, GitError> {
        let repo = Repo::open(std::path::Path::new(&project.repo), &project.main_branch)?;
        let range = range(&repo, id, card.merged_sha.is_some(), landed, worked)?;
        what(&repo, range)
    };
    Ok(asked().map_err(|error| {
        let said = error.to_string();
        said.lines().next().unwrap_or_default().to_owned()
    }))
}

fn range(
    repo: &Repo,
    card: CardId,
    merged: bool,
    landed: Option<Landed>,
    worked: bool,
) -> Result<Range, GitError> {
    if merged {
        let Some(Landed { sha, base }) = landed.filter(|landed| !landed.sha.is_empty()) else {
            return Ok(Range::Not(CardChanges::Nothing));
        };
        // A history rewritten since may have dropped where the merge started.
        let base = match base {
            Some(base) if repo.has_commit(&base)? => Some(base),
            _ => None,
        };
        let last_only = base.is_none();
        let base = match base {
            Some(base) => base,
            None => repo.parent(&sha)?.unwrap_or_else(|| sha.clone()),
        };
        return Ok(Range::Between { base, head: sha, landed: true, last_only });
    }
    if let Some((base, head)) = repo.branch_range(card)? {
        return Ok(Range::Between { base, head, landed: false, last_only: false });
    }
    // A card reopened after its merge has no branch until its next run.
    Ok(Range::Not(match worked && landed.is_none() {
        true => CardChanges::Gone { branch: format!("card/{card}") },
        false => CardChanges::None,
    }))
}

fn told(changes: wzdr_git::Changes) -> ChangeSet {
    ChangeSet {
        base: changes.base,
        head: changes.head,
        commits: changes
            .commits
            .into_iter()
            .map(|commit| ChangeCommit {
                sha: commit.sha,
                subject: commit.subject,
                author: commit.author,
                at: commit.at.saturating_mul(1000),
            })
            .collect(),
        commit_count: changes.commit_count,
        files: changes
            .files
            .into_iter()
            .map(|file| ChangedFile {
                path: file.path,
                from: file.from,
                kind: match file.state {
                    FileState::Added => ChangeKind::Added,
                    FileState::Modified => ChangeKind::Modified,
                    FileState::Deleted => ChangeKind::Deleted,
                    FileState::Renamed => ChangeKind::Renamed,
                },
                added: file.lines.map(|(added, _)| added),
                removed: file.lines.map(|(_, removed)| removed),
            })
            .collect(),
        file_count: changes.file_count,
        added: changes.added,
        removed: changes.removed,
    }
}
