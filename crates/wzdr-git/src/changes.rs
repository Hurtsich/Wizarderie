//! What a card changes, for a page to show: its commits, its files, the lines of one file.
//!
//! Read from the root, between two commits: no worktree is looked at. The plumbing of git is asked,
//! which reads none of the user's display settings, and no program a repository can name runs
//! (`--no-ext-diff`, `--no-textconv`). Every answer is bounded: an agent can commit anything.

use std::time::Duration;

use crate::run::git;
use crate::{GitError, Repo};

/// The commits told one by one; the count is always whole.
pub const MAX_COMMITS: usize = 50;
/// The files told one by one; the count and the sums are always whole.
pub const MAX_FILES: usize = 300;
/// The lines told of one file, its context lines among them.
pub const MAX_LINES: usize = 10_000;
/// The characters told of one line.
pub const MAX_LINE_CHARS: usize = 1_000;

/// What one answer of git may weigh.
const MAX_BYTES: usize = 8 * 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(20);
/// git compares every file that went with every file that came: past this many, only the files whose
/// content did not change at all are told as renamed.
const RENAMES: &str = "-l200";
/// A file past this size is told as a binary one: its lines are not computed.
const BIG_FILE: &str = "core.bigFileThreshold=8m";

/// Two commits and what lies between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    pub base: String,
    pub head: String,
    /// Oldest first. When there are more than [`MAX_COMMITS`], the last ones.
    pub commits: Vec<Commit>,
    pub commit_count: u32,
    /// By path, at most [`MAX_FILES`].
    pub files: Vec<FileChange>,
    pub file_count: u32,
    pub added: u64,
    pub removed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub subject: String,
    pub author: String,
    /// Seconds.
    pub at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    /// The name it had, when it was renamed.
    pub from: Option<String>,
    pub state: FileState,
    /// Added, then removed; `None` for a file git does not compare line by line.
    pub lines: Option<(u32, u32)>,
}

/// Lines that follow each other, as git writes them: each opens on ` `, `+`, `-` or `\`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: u32,
    pub new_start: u32,
    /// What git found the lines to be in: a function's first line, most often.
    pub heading: String,
    pub lines: Vec<String>,
}

/// What there is to read of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Patch {
    /// `cut`: there is more than what is told.
    Lines {
        hunks: Vec<Hunk>,
        cut: bool,
    },
    Binary,
    /// The file changed and none of its lines did: a new name, other permissions, an empty file.
    NoLine,
    /// These two commits do not differ on this path.
    Unchanged,
}

impl Repo {
    /// Where the card's branch left the main one, and its tip. `None` when there is no branch.
    pub fn branch_range(&self, card: i64) -> Result<Option<(String, String)>, GitError> {
        let Some(tip) = self.tip(card)? else { return Ok(None) };
        let base = git(self.root()).args(["merge-base", &self.main_sha()?, &tip]).line()?;
        Ok(Some((base, tip)))
    }

    /// Whether the repository still holds this commit.
    pub fn has_commit(&self, sha: &str) -> Result<bool, GitError> {
        let commit = format!("{sha}^{{commit}}");
        Ok(git(self.root()).args(["cat-file", "-e", &commit]).output()?.code == Some(0))
    }

    /// The first parent of a commit; `None` for the first of a history.
    pub fn parent(&self, sha: &str) -> Result<Option<String>, GitError> {
        Ok(self.parents(sha)?.into_iter().next())
    }

    /// The commit the main branch was at before the work of `tip` landed on it as `sha`, by another
    /// hand than ours: a forge makes a merge commit, one commit of all, or as many as there were.
    /// The last case is known by the subjects, which it keeps.
    pub fn landed_from(&self, tip: &str, sha: &str) -> Result<String, GitError> {
        let parents = self.parents(sha)?;
        let Some(before) = parents.first() else { return Ok(sha.to_owned()) };
        if parents.len() > 1 {
            return Ok(before.clone());
        }
        let theirs = git(self.root()).args(["merge-base", tip, before]).line()?;
        let ours = self.subjects(&format!("{theirs}..{tip}"))?;
        let landed = self.subjects(&format!("{theirs}..{sha}"))?;
        let same = ours.iter().zip(&landed).take_while(|(one, other)| one == other).count();
        git(self.root()).args(["rev-parse", "--verify", &format!("{sha}~{}", same.max(1))]).line()
    }

    /// Everything between two commits but the lines.
    pub fn changes(&self, base: &str, head: &str) -> Result<Changes, GitError> {
        let range = format!("{base}..{head}");
        let count = git(self.root()).args(["rev-list", "--count", &range]).line()?;
        let commits = self.log(&range)?;
        let (out, cut) = git(self.root())
            .args(["-c", BIG_FILE, "diff-tree", "-r", "-z", "-M", RENAMES, "--raw", "--numstat"])
            .args(["--no-ext-diff", "--no-textconv", base, head, "--"])
            .head(MAX_BYTES, PATIENCE)?;
        if cut {
            return Err(GitError::TooMuch(range));
        }
        let mut files = files_of(&out)
            .ok_or_else(|| GitError::TooMuch(format!("{range}: the answer of git is not read")))?;
        let file_count = u32::try_from(files.len()).unwrap_or(u32::MAX);
        let sum = |pick: fn((u32, u32)) -> u32| {
            files.iter().filter_map(|f| f.lines).map(|l| u64::from(pick(l))).sum()
        };
        let (added, removed) = (sum(|l| l.0), sum(|l| l.1));
        files.truncate(MAX_FILES);
        Ok(Changes {
            base: base.to_owned(),
            head: head.to_owned(),
            commits,
            commit_count: count.parse().unwrap_or_default(),
            files,
            file_count,
            added,
            removed,
        })
    }

    /// The lines of one file between two commits. `from` is the name it had, if it was renamed.
    pub fn patch(
        &self,
        base: &str,
        head: &str,
        path: &str,
        from: Option<&str>,
    ) -> Result<Patch, GitError> {
        let (out, cut) = git(self.root())
            // A path is a name, never a pattern.
            .args(["--literal-pathspecs", "-c", BIG_FILE, "diff-tree", "-r", "-p", "-M"])
            .args(["--no-ext-diff", "--no-textconv", "--no-color", "--unified=3", base, head])
            .arg("--")
            .args(from)
            .arg(path)
            .head(MAX_BYTES, PATIENCE)?;
        Ok(patch_of(&out, cut))
    }

    fn parents(&self, sha: &str) -> Result<Vec<String>, GitError> {
        let line = git(self.root()).args(["rev-list", "--parents", "-n1", sha]).line()?;
        Ok(line.split(' ').skip(1).map(str::to_owned).collect())
    }

    /// The subjects of a range, newest first.
    fn subjects(&self, range: &str) -> Result<Vec<String>, GitError> {
        let out = git(self.root()).args(LOG).args(["--format=%s", range, "--"]).run()?;
        Ok(crate::nul_separated(&out))
    }

    fn log(&self, range: &str) -> Result<Vec<Commit>, GitError> {
        let most = format!("-n{MAX_COMMITS}");
        let out = git(self.root())
            .args(LOG)
            .args([most.as_str(), "--format=%H%n%ct%n%an%n%s", range, "--"])
            .run()?;
        let mut commits: Vec<Commit> = crate::nul_separated(&out)
            .iter()
            .filter_map(|entry| {
                let mut parts = entry.splitn(4, '\n');
                Some(Commit {
                    sha: parts.next()?.to_owned(),
                    at: parts.next()?.parse().ok()?,
                    author: parts.next()?.to_owned(),
                    subject: clipped(parts.next()?),
                })
            })
            .collect();
        commits.reverse();
        Ok(commits)
    }
}

/// `git log` with what a user's settings add to it left out.
const LOG: [&str; 6] =
    ["log", "-z", "--no-patch", "--no-show-signature", "--no-notes", "--no-color"];

/// The files of `diff-tree -z --raw --numstat`: the raw entries of all, then the counts of all, in
/// the same order. `None` for an answer that is not that.
fn files_of(out: &[u8]) -> Option<Vec<FileChange>> {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let mut fields = out.split(|b| *b == 0).peekable();
    let mut files = Vec::new();
    while let Some(raw) = fields.next_if(|field| field.starts_with(b":")) {
        // `:<mode> <mode> <id> <id> <letter>[score]`
        let state = match raw.split(|b| *b == b' ').nth(4)?.first()? {
            b'A' => FileState::Added,
            b'D' => FileState::Deleted,
            b'R' => FileState::Renamed,
            _ => FileState::Modified,
        };
        let first = text(fields.next()?);
        let (path, from) = match state {
            FileState::Renamed => (text(fields.next()?), Some(first)),
            _ => (first, None),
        };
        files.push(FileChange { path, from, state, lines: None });
    }
    for file in &mut files {
        // `<added>\t<removed>\t<path>`, or an empty path followed by the two names.
        let counts = text(fields.next()?);
        let mut parts = counts.splitn(3, '\t');
        let (added, removed, path) = (parts.next()?, parts.next()?, parts.next()?);
        if path.is_empty() {
            fields.next()?;
            fields.next()?;
        }
        file.lines = added.parse().ok().zip(removed.parse().ok());
    }
    Some(files)
}

/// The hunks of `diff-tree -p`. A hunk's header says how many lines follow: nothing a line holds can
/// be taken for a header.
fn patch_of(out: &[u8], mut cut: bool) -> Patch {
    if out.is_empty() {
        return Patch::Unchanged;
    }
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut binary = false;
    // What the hunk under way still announces, of the old file and of the new one.
    let (mut old, mut new) = (0u32, 0u32);
    let mut told = 0;
    let mut lines = out.split(|b| *b == b'\n').peekable();
    while let Some(line) = lines.next() {
        // What follows the last end of line: nothing, or a line cut in two.
        if lines.peek().is_none() {
            break;
        }
        if old == 0 && new == 0 {
            if line.starts_with(b"@@ ") {
                let Some((hunk, counts)) = header(&String::from_utf8_lossy(line)) else { continue };
                if told >= MAX_LINES {
                    cut = true;
                    break;
                }
                (old, new) = counts;
                hunks.push(hunk);
            } else if line.starts_with(b"\\") {
                // « No newline at end of file », of the last line of the hunk.
                if let Some(hunk) = hunks.last_mut() {
                    hunk.lines.push(String::from_utf8_lossy(line).into_owned());
                }
            } else if line.starts_with(b"Binary files ") {
                binary = true;
            }
            continue;
        }
        match line.first() {
            Some(b'+') => new = new.saturating_sub(1),
            Some(b'-') => old = old.saturating_sub(1),
            Some(b'\\') => {}
            _ => (old, new) = (old.saturating_sub(1), new.saturating_sub(1)),
        }
        if told >= MAX_LINES {
            cut = true;
            break;
        }
        told += 1;
        if let Some(hunk) = hunks.last_mut() {
            hunk.lines.push(clipped(&String::from_utf8_lossy(line)));
        }
    }
    match (hunks.is_empty(), binary) {
        (false, _) => Patch::Lines { hunks, cut },
        (true, true) => Patch::Binary,
        (true, false) => Patch::NoLine,
    }
}

/// `@@ -<start>[,<count>] +<start>[,<count>] @@ <heading>`
fn header(line: &str) -> Option<(Hunk, (u32, u32))> {
    let (ranges, heading) = line.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |text: &str| -> Option<(u32, u32)> {
        match text.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    let ((old_start, old_count), (new_start, new_count)) = (range(old)?, range(new)?);
    let heading = clipped(heading.trim());
    Some((Hunk { old_start, new_start, heading, lines: Vec::new() }, (old_count, new_count)))
}

fn clipped(line: &str) -> String {
    match line.char_indices().nth(MAX_LINE_CHARS) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_is_not_the_two_lists_is_no_list() {
        assert_eq!(files_of(b""), Some(Vec::new()));
        assert_eq!(files_of(b":100644 100644 a b M\0one\0"), None);
    }

    #[test]
    fn a_removed_line_that_looks_like_a_header_stays_a_line() {
        let out = b"--- a/x\n+++ b/x\n@@ -1,2 +1 @@\n-@@ -9,9 +9,9 @@\n--- a/y\n+kept\n";
        let Patch::Lines { hunks, cut } = patch_of(out, false) else { panic!("no line") };
        assert!(!cut);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].lines, ["-@@ -9,9 +9,9 @@", "--- a/y", "+kept"]);
    }
}
