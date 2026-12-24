//! The only crate that runs `git` (GC2).
//!
//! It knows nothing of the board: a card is a number, its branch `card/<n>`, its worktree
//! `.worktrees/card-<n>` and its private object store `<objects_root>/card-<n>`.
//!
//! No function runs `git` with its current directory inside a [`Workspace`]: an agent can make a
//! `git` run there execute a program of its own. Facts about a card are read from the root, and the
//! engine rebases in a [`Detached`] worktree that no agent wrote.

mod changes;
mod run;

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub use changes::{
    Changes, Commit, FileChange, FileState, Hunk, MAX_COMMITS, MAX_FILES, MAX_LINE_CHARS,
    MAX_LINES, Patch,
};
use run::git;

/// What `git --version` prints; none when git is not there. Touches no repository.
pub fn version() -> Option<String> {
    check_version().ok()
}

/// `version`, saying why there is none.
pub fn check_version() -> Result<String, String> {
    let line = git(Path::new("/")).arg("--version").line().map_err(|error| match error {
        // No exit code: it did not run at all.
        GitError::Command { code: None, stderr, .. } => format!("cannot run `git`: {stderr}"),
        GitError::Command { stderr, .. } => stderr.trim().to_owned(),
        other => other.to_string(),
    })?;
    match line.is_empty() {
        true => Err("`git --version` printed nothing".to_owned()),
        false => Ok(line),
    }
}

/// The name and email git would sign a commit of `root` with, when both are set (never a guess).
pub fn identity(root: &Path) -> Option<(String, String)> {
    let read = |key: &str| {
        let value = git(root).args(["config", "--get", key]).line().ok()?;
        Some(value.trim().to_owned()).filter(|value| !value.is_empty())
    };
    Some((read("user.name")?, read("user.email")?))
}

/// Writes `user.name` and `user.email` in the configuration of the repository at `root`.
pub fn set_identity(root: &Path, name: &str, email: &str) -> Result<(), GitError> {
    for (key, value) in [("user.name", name), ("user.email", email)] {
        git(root).args(["config", key, value]).run()?;
    }
    Ok(())
}

/// Held while the repository's alternates file is rewritten: two cards share it.
static ALTERNATES: Mutex<()> = Mutex::new(());

/// Held while a worktree is added, while its link files are rewritten, while its admin folder is
/// removed and while worktrees are pruned. git makes an admin folder before it fills it, and each link
/// file is removed before it is written again: `git worktree prune`, which covers every card, deletes
/// the folder it finds without them, and `git worktree add`, which reads every other one, dies on it.
static LINKS: Mutex<()> = Mutex::new(());

fn hold_links() -> MutexGuard<'static, ()> {
    LINKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a push or a fetch is given.
pub const REMOTE_SECS: u64 = 600;

/// Who commits a rebase when the user configured no identity.
const MERGE_NAME: &str = "wzdr-merge";
const MERGE_EMAIL: &str = "merge@wzdr.invalid";

/// Paths given to one `git status` call, to stay under the system's argument limit.
const PATHS_PER_CALL: usize = 500;

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("{0} is not the root of a git repository")]
    NotARepository(String),
    #[error("{0} is not the main checkout of its repository")]
    NotMainCheckout(String),
    #[error("branch {branch} is held by the worktree {holder}")]
    BranchHeld { branch: String, holder: String },
    #[error(
        "an object is missing or corrupt: {0}\nRun `git fsck --full` in the repository to inspect it; do not delete any card's store before it is repaired."
    )]
    Corrupt(String),
    /// What lies between two commits is past what is read for a page.
    #[error("too much to list between two commits: {0}")]
    TooMuch(String),
    /// A `git` call, or a file operation on the repository, that failed.
    #[error("`{args}` failed (code {code:?}): {stderr}")]
    Command { args: String, code: Option<i32>, stderr: String },
}

/// A repository, opened on its main checkout.
#[derive(Debug, Clone)]
pub struct Repo {
    root: PathBuf,
    git_dir: PathBuf,
    main_branch: String,
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub card: i64,
    pub path: PathBuf,
    pub branch: String,
    pub objects: PathBuf,
    pub admin: PathBuf,
}

/// A worktree of the engine's own, on no branch.
#[derive(Debug, Clone)]
pub struct Detached {
    pub path: PathBuf,
    pub admin: PathBuf,
    pub sha: String,
}

/// What a sandbox must show of the repository, and the environment git needs in it. The worktree
/// the run works in is not part of it: the caller mounts it.
#[derive(Debug, Clone)]
pub struct GitMounts {
    pub read_only: Vec<PathBuf>,
    pub read_write: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebaseOutcome {
    Rebased { tip: String },
    Conflict { files: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FfOutcome {
    Advanced { sha: String },
    MainMoved,
    MainDirty { files: Vec<String> },
}

impl Repo {
    pub fn open(root: &Path, main_branch: &str) -> Result<Repo, GitError> {
        let shown = root.display().to_string();
        let not_a_repository = || GitError::NotARepository(shown.clone());
        let root = fs::canonicalize(root).map_err(|_| not_a_repository())?;
        if !root.is_dir() {
            return Err(not_a_repository());
        }
        let top = git(&root).args(["rev-parse", "--show-toplevel"]).output()?;
        if top.code != Some(0) {
            let bare = git(&root).args(["rev-parse", "--is-bare-repository"]).output()?;
            return Err(if bare.stdout.starts_with(b"true") {
                GitError::NotMainCheckout(shown)
            } else {
                not_a_repository()
            });
        }
        // A folder inside a repository is not a repository: git answers for the one around it.
        if fs::canonicalize(path_of(&top.stdout)).ok().as_deref() != Some(root.as_path()) {
            return Err(not_a_repository());
        }
        let dir = |which: &str| -> Result<PathBuf, GitError> {
            let out = git(&root).args(["rev-parse", "--path-format=absolute", which]).run()?;
            Ok(path_of(&out))
        };
        let git_dir = dir("--git-dir")?;
        if git_dir != dir("--git-common-dir")? {
            return Err(GitError::NotMainCheckout(shown));
        }
        Ok(Repo { root, git_dir, main_branch: main_branch.to_owned() })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Writes `.worktrees/` in `.git/info/exclude`, once.
    pub fn ensure_excluded(&self) -> Result<(), GitError> {
        const LINE: &str = ".worktrees/";
        let info = self.git_dir.join("info");
        let exclude = info.join("exclude");
        let mut content = read_or_empty(&exclude)?;
        if content.split(|b| *b == b'\n').any(|line| line == LINE.as_bytes()) {
            return Ok(());
        }
        if !content.is_empty() && !content.ends_with(b"\n") {
            content.push(b'\n');
        }
        content.extend_from_slice(LINE.as_bytes());
        content.push(b'\n');
        fs::create_dir_all(&info).map_err(io("create", &info))?;
        fs::write(&exclude, content).map_err(io("write", &exclude))
    }

    /// The paths of a card; creates nothing.
    pub fn workspace(&self, card: i64, objects_root: &Path) -> Workspace {
        let name = format!("card-{card}");
        Workspace {
            card,
            path: self.root.join(".worktrees").join(&name),
            branch: format!("card/{card}"),
            objects: objects_root.join(&name),
            admin: self.git_dir.join("worktrees").join(&name),
        }
    }

    /// Makes the card's branch, store and worktree, or repairs what an earlier run left.
    pub fn prepare(&self, ws: &Workspace) -> Result<(), GitError> {
        for dir in [self.card_refs(), self.card_logs(), ws.objects.clone()] {
            fs::create_dir_all(&dir).map_err(io("create", &dir))?;
        }
        self.add_alternate(&ws.objects)?;
        // The folders of the card branches are writable by agents: a link planted where the host is
        // about to write would make it write elsewhere.
        for file in [self.card_refs(), self.card_logs()].map(|d| d.join(ws.card.to_string())) {
            if file.is_symlink() {
                fs::remove_file(&file).map_err(io("remove", &file))?;
            }
        }
        if self.tip(ws.card)?.is_none() {
            let main = self.main_ref();
            git(&self.root).args(["branch", "--no-track", &ws.branch, &main]).run()?;
        }
        if has_content(&ws.path)? {
            self.restore_links(ws)?;
            self.refuse_held(ws)
        } else {
            self.add_worktree(ws)
        }
    }

    /// Puts away what an earlier life of this card number left in the repository: a card made after a
    /// restored backup gets the number of one the board lost, and `prepare` would hand it that card's
    /// branch and commits. The worktree and the store go; the work is kept on `lost/card-<n>-<sha>`,
    /// which is returned. `None` when nothing was there (or a branch with no commit of its own).
    pub fn set_aside(&self, ws: &Workspace) -> Result<Option<String>, GitError> {
        let tip = self.tip(ws.card)?;
        let kept = match (&tip, self.ahead(ws.card)?) {
            (Some(tip), Some(n)) if n > 0 => {
                let short: String = tip.chars().take(8).collect();
                Some((tip.clone(), format!("lost/card-{}-{short}", ws.card)))
            }
            _ => None,
        };
        let leftovers =
            tip.is_some() || ws.path.exists() || ws.objects.exists() || ws.admin.exists();
        if !leftovers {
            return Ok(None);
        }
        // The store is imported first, so the kept branch has its objects.
        self.cleanup(ws, false)?;
        if let Some((tip, name)) = &kept {
            git(&self.root).args(["update-ref", &format!("refs/heads/{name}"), tip]).run()?;
        }
        if tip.is_some() {
            git(&self.root)
                .args(["update-ref", "--no-deref", "-d", &format!("refs/heads/{}", ws.branch)])
                .run()?;
        }
        Ok(kept.map(|(_, name)| name))
    }

    /// What an agent's work run needs: its four writable git paths, the cards' stores to read and its
    /// environment. The branches of the live cards share one folder, which the agent sees: without
    /// their stores, any git command that walks them fails.
    pub fn work_mounts(&self, ws: &Workspace, role: &str) -> GitMounts {
        let text = |path: &Path| path.display().to_string();
        let name = format!("wzdr-{role}");
        let email = format!("{role}@wzdr.invalid");
        let env = [
            ("GIT_OBJECT_DIRECTORY", text(&ws.objects)),
            ("GIT_ALTERNATE_OBJECT_DIRECTORIES", text(&self.git_dir.join("objects"))),
            ("GIT_CONFIG_COUNT", "1".to_owned()),
            ("GIT_CONFIG_KEY_0", "gc.auto".to_owned()),
            ("GIT_CONFIG_VALUE_0", "0".to_owned()),
            ("GIT_AUTHOR_NAME", name.clone()),
            ("GIT_AUTHOR_EMAIL", email.clone()),
            ("GIT_COMMITTER_NAME", name),
            ("GIT_COMMITTER_EMAIL", email),
        ];
        GitMounts {
            read_only: vec![self.root.clone(), stores_of(ws)],
            read_write: vec![
                ws.objects.clone(),
                ws.admin.clone(),
                self.card_refs(),
                self.card_logs(),
            ],
            env: env.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        }
    }

    /// The arguments of `git` that tell whether a worktree is clean, to be run in a sandbox.
    pub fn status_args(&self) -> Vec<String> {
        vec!["status".to_owned(), "--porcelain".to_owned()]
    }

    /// A git folder for that question, made at `at`, where no agent writes: the card's `HEAD` and
    /// index are copies, the repository is named by the board. The environment returned makes `git`
    /// read it, whatever the worktree's `.git` and `commondir` links have become — an agent can
    /// rewrite both, and `git` reads `commondir` even when it is told where the repository is.
    pub fn status_dir(&self, ws: &Workspace, at: &Path) -> Result<Vec<(String, String)>, GitError> {
        fs::create_dir_all(at).map_err(io("create", at))?;
        for name in ["HEAD", "index"] {
            let from = ws.admin.join(name);
            // Only a plain file is read: an agent could put a pipe or a link.
            if !from.symlink_metadata().is_ok_and(|m| m.is_file()) {
                return Err(io("read", &from)(ErrorKind::InvalidData.into()));
            }
            replace(&at.join(name), &fs::read(&from).map_err(io("read", &from))?)?;
        }
        replace(&at.join("commondir"), &line_of(&self.git_dir))?;
        let env = [("GIT_DIR", at), ("GIT_WORK_TREE", &ws.path)];
        Ok(env.map(|(name, path)| (name.to_owned(), path.display().to_string())).to_vec())
    }

    /// Makes a worktree at `at`, on no branch, at the commit `sha`. What was at `at` is deleted.
    pub fn detach(&self, at: &Path, sha: &str) -> Result<Detached, GitError> {
        let sha = self.commit_id(sha)?;
        self.discard(at)?;
        if let Some(parent) = at.parent() {
            fs::create_dir_all(parent).map_err(io("create", parent))?;
        }
        let held = hold_links();
        git(&self.root).args(["worktree", "add", "--detach"]).arg(at).arg(&sha).run()?;
        drop(held);
        // Fresh from git, nobody else wrote it yet. Its name is not always the folder's.
        let admin = admin_of(at)?;
        Ok(Detached { path: at.to_owned(), admin, sha })
    }

    /// What a review run needs: the cards' objects to read, its own worktree's admin folder.
    pub fn review_mounts(&self, ws: &Workspace, review: &Detached) -> GitMounts {
        GitMounts {
            read_only: vec![self.root.clone(), stores_of(ws)],
            read_write: vec![review.admin.clone()],
            env: Vec::new(),
        }
    }

    /// Deletes a worktree's folder, whatever it holds, and unregisters it.
    pub fn discard(&self, path: &Path) -> Result<(), GitError> {
        let admins = self.admins_of(path)?;
        remove_tree(path)?;
        let _held = hold_links();
        for admin in admins {
            remove_tree(&admin)?;
        }
        git(&self.root).args(["worktree", "prune", "--expire", "now"]).run()?;
        Ok(())
    }

    /// The commit of the card's branch; `None` when there is no branch.
    pub fn tip(&self, card: i64) -> Result<Option<String>, GitError> {
        let name = format!("refs/heads/card/{card}");
        let out = git(&self.root).args(["rev-parse", "--verify", "--quiet", &name]).output()?;
        match out.code {
            Some(0) => Ok(Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())),
            Some(1) => Ok(None),
            code => Err(GitError::Command { args: name, code, stderr: out.stderr }),
        }
    }

    /// How many commits the card's branch has that the main branch does not.
    pub fn ahead(&self, card: i64) -> Result<Option<u32>, GitError> {
        let Some(tip) = self.tip(card)? else { return Ok(None) };
        let range = format!("{}..{tip}", self.main_ref());
        let count = git(&self.root).args(["rev-list", "--count", &range]).line()?;
        count.parse().map(Some).map_err(|_| GitError::Command {
            args: format!("rev-list --count {range}"),
            code: Some(0),
            stderr: count,
        })
    }

    /// The files that differ between two commits; a renamed file is listed under both names.
    pub fn changed_files(&self, from: &str, to: &str) -> Result<Vec<String>, GitError> {
        let out = git(&self.root)
            .args(["diff", "--name-only", "--no-renames", "--no-ext-diff", "-z", from, to, "--"])
            .run()?;
        Ok(nul_separated(&out))
    }

    pub fn main_sha(&self) -> Result<String, GitError> {
        self.commit_id(&self.main_ref())
    }

    /// Rebases a worktree of the engine's own on the main branch. A conflict is aborted.
    pub fn rebase(&self, tree: &Detached) -> Result<RebaseOutcome, GitError> {
        self.rebase_dated(tree, None)
    }

    /// [`Repo::rebase`] whose new commits carry the committer date of the commit that is rebased:
    /// the same commit on the same main branch gives the same tip each time (unless the user's git
    /// signs its commits), so that a try again pushes the branch of the try before.
    pub fn rebase_reproducible(&self, tree: &Detached) -> Result<RebaseOutcome, GitError> {
        let date = git(&self.root)
            .args(["log", "-1", "--no-show-signature", "--date=raw", "--format=%cd", &tree.sha])
            .line()?;
        self.rebase_dated(tree, Some(&date))
    }

    fn rebase_dated(&self, tree: &Detached, date: Option<&str>) -> Result<RebaseOutcome, GitError> {
        let main = self.main_sha()?;
        let mut call = git(&tree.path).args([
            "-c",
            "rebase.autoStash=false",
            "-c",
            "rebase.updateRefs=false",
            "-c",
            "rerere.enabled=false",
        ]);
        if !self.has_identity()? {
            let name = format!("user.name={MERGE_NAME}");
            let email = format!("user.email={MERGE_EMAIL}");
            call = call.args(["-c", &name, "-c", &email]);
        }
        if let Some(date) = date {
            call = call.env("GIT_COMMITTER_DATE", date);
        }
        let out = call.args(["rebase", &main]).output()?;
        if out.code == Some(0) {
            let tip = git(&tree.path).args(["rev-parse", "HEAD"]).line()?;
            return Ok(RebaseOutcome::Rebased { tip });
        }
        let unmerged =
            git(&tree.path).args(["diff", "--name-only", "--diff-filter=U", "-z"]).run()?;
        let files = nul_separated(&unmerged);
        // Fails when the rebase never started: there is nothing to undo then.
        git(&tree.path).args(["rebase", "--abort"]).output()?;
        if files.is_empty() {
            Err(GitError::Command { args: "rebase".to_owned(), code: out.code, stderr: out.stderr })
        } else {
            Ok(RebaseOutcome::Conflict { files })
        }
    }

    /// Packs what `tip` adds to the main branch into the repository's own store, after checking that
    /// the pack holds all of it without the cards' stores.
    pub fn import(&self, tip: &str) -> Result<(), GitError> {
        let tip = self.commit_id(tip).map_err(corrupt)?;
        let main = self.main_sha()?;
        let new = git(&self.root)
            .args(["rev-list", "--objects", &tip, "--not", &main])
            .run()
            .map_err(corrupt)?;
        if new.is_empty() {
            return Ok(());
        }

        // Built and checked aside: a pack that fails leaves the repository's store as it was.
        let pack = self.pack_aside(new)?;

        // Then it must be complete: the scratch folder becomes the repository's store as it is without the cards' stores.
        self.set_stores_aside(&pack.0)?;
        let check = git(&self.root)
            .env("GIT_OBJECT_DIRECTORY", &pack.0.0)
            .args(["rev-list", "--objects", "--quiet", &tip, "--not", &main])
            .output()?;
        if check.code == Some(0) {
            return self.keep_pack(pack);
        }

        // A `git gc` run while a merged card's store is still there drops from the repository what
        // that store also holds, leaving `main` leaning on it: pack those objects back too.
        let base = self.missing_from_main(&pack.0, &main)?;
        if base.is_empty() {
            return Err(corrupt(GitError::Command {
                args: format!("rev-list --objects --quiet {tip} --not {main}"),
                code: check.code,
                stderr: check.stderr,
            }));
        }
        let base_pack = self.pack_aside(base)?;
        self.set_stores_aside(&base_pack.0)?;
        let base_packs = base_pack.0.0.join("pack");
        for file in &pack.1 {
            link_into(file, &base_packs)?;
        }
        git(&self.root)
            .env("GIT_OBJECT_DIRECTORY", &base_pack.0.0)
            .args(["rev-list", "--objects", "--quiet", &tip, "--not", &main])
            .run()
            .map_err(corrupt)?;
        self.keep_pack(base_pack)?;
        self.keep_pack(pack)
    }

    /// Objects reachable from `main` that `scratch` (the repository's store without the cards'
    /// stores, plus the pack being imported) does not hold.
    fn missing_from_main(&self, scratch: &Scratch, main: &str) -> Result<Vec<u8>, GitError> {
        let on_main =
            git(&self.root).args(["rev-list", "--objects", main]).run().map_err(corrupt)?;
        let ids: Vec<u8> = on_main
            .split(|b| *b == b'\n')
            .filter_map(|line| line.split(|b| *b == b' ').next())
            .filter(|id| !id.is_empty())
            .flat_map(|id| [id, b"\n"].concat())
            .collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self
            .missing(scratch, ids)?
            .into_iter()
            .flat_map(|id| [id.as_slice(), b"\n"].concat())
            .collect())
    }

    /// Packs into the repository's own store what only the card's store holds of the objects the
    /// repository uses: a `git gc` of the user drops from the repository whatever a store also has.
    /// The other cards' branches are not asked: an agent writes them, and their objects are in their
    /// stores.
    fn keep_objects(&self, store: &Path) -> Result<(), GitError> {
        let held = git(&self.root)
            .env("GIT_OBJECT_DIRECTORY", store)
            .args(["cat-file", "--batch-all-objects", "--batch-check=%(objectname)"])
            .run()
            .map_err(corrupt)?;
        let aside = Scratch::new(&self.git_dir)?;
        self.set_stores_aside(&aside)?;
        let missing = self.missing(&aside, held)?;
        if missing.is_empty() {
            return Ok(());
        }
        // Asked only now: it walks the whole history.
        let used = git(&self.root)
            // `--single-worktree` first: it holds for what follows it.
            .args(["rev-list", "--objects", "--single-worktree"])
            .args(["--exclude=refs/heads/card/*", "--all", "--indexed-objects"])
            // What only a reflog holds (an older stash, a merge undone); an entry may be stale.
            .args(["--ignore-missing", "--stdin"])
            .stdin(self.reflog_ids()?)
            .run()
            .map_err(corrupt)?;
        let wanted: Vec<u8> = used
            .split(|b| *b == b'\n')
            .filter_map(|line| line.split(|b| *b == b' ').next())
            .filter(|id| missing.contains(*id))
            .flat_map(|id| [id, b"\n"].concat())
            .collect();
        if wanted.is_empty() {
            return Ok(());
        }
        self.keep_pack(self.pack_aside(wanted)?)
    }

    /// Every id the reflogs of the repository name, one a line, but those of the card branches and
    /// of the other worktrees.
    fn reflog_ids(&self) -> Result<Vec<u8>, GitError> {
        let logs = self.git_dir.join("logs");
        let cards = self.card_logs();
        let mut left = vec![logs.join("HEAD"), logs.join("refs")];
        let mut ids = Vec::new();
        while let Some(path) = left.pop() {
            let Ok(meta) = path.symlink_metadata() else { continue };
            if meta.is_dir() && path != cards {
                left.extend(entries(&path)?);
            } else if meta.is_file() {
                // A line opens on the id before and the id after, all zeroes for none.
                for line in read_or_empty(&path)?.split(|b| *b == b'\n') {
                    for id in line.split(|b| *b == b' ').take(2) {
                        if id.iter().any(|b| *b != b'0') {
                            ids.extend([id, b"\n"].concat());
                        }
                    }
                }
            }
        }
        Ok(ids)
    }

    /// The ids among `ids`, one a line, that `scratch` as a store does not have.
    fn missing(&self, scratch: &Scratch, ids: Vec<u8>) -> Result<HashSet<Vec<u8>>, GitError> {
        let answer = git(&self.root)
            .env("GIT_OBJECT_DIRECTORY", &scratch.0)
            .args(["cat-file", "--batch-check=%(objectname)"])
            .stdin(ids)
            .run()
            .map_err(corrupt)?;
        Ok(answer
            .split(|b| *b == b'\n')
            .filter_map(|line| line.strip_suffix(b" missing"))
            .map(<[u8]>::to_vec)
            .collect())
    }

    /// A pack of `objects` in a scratch folder, with its files; every object in it is checked.
    fn pack_aside(&self, objects: Vec<u8>) -> Result<(Scratch, Vec<PathBuf>), GitError> {
        let scratch = Scratch::new(&self.git_dir)?;
        let (packs, info) = (scratch.0.join("pack"), scratch.0.join("info"));
        let alternates = info.join("alternates");
        for dir in [&packs, &info] {
            fs::create_dir(dir).map_err(io("create", dir))?;
        }
        fs::write(&alternates, line_of(&self.git_dir.join("objects")))
            .map_err(io("write", &alternates))?;
        let hash = git(&self.root)
            .env("GIT_OBJECT_DIRECTORY", &scratch.0)
            .args(["pack-objects", "-q"])
            .arg(packs.join("pack"))
            .stdin(objects)
            .line()
            .map_err(corrupt)?;
        // Every object is hashed again: a loose object with another content is packed as it is.
        let pack = packs.join(format!("pack-{hash}.pack"));
        git(&self.root).args(["index-pack", "--verify"]).arg(&pack).run().map_err(corrupt)?;
        let made = entries(&packs)?;
        Ok((scratch, made))
    }

    /// Makes `scratch` show, beside what it holds, the repository's store without the cards' stores.
    fn set_stores_aside(&self, scratch: &Scratch) -> Result<(), GitError> {
        let objects = self.git_dir.join("objects");
        let (packs, info) = (scratch.0.join("pack"), scratch.0.join("info"));
        for dir in [&packs, &info] {
            fs::create_dir_all(dir).map_err(io("create", dir))?;
        }
        let mut others = Vec::new();
        for line in self.alternate_lines()? {
            let path = Path::new(std::ffi::OsStr::from_bytes(&line));
            if !line.is_empty() && !line.starts_with(b"#") && card_of(path).is_none() {
                others.extend(line_of(&objects.join(path)));
            }
        }
        let alternates = info.join("alternates");
        fs::write(&alternates, others).map_err(io("write", &alternates))?;
        for entry in entries(&objects)? {
            match entry.file_name().and_then(|n| n.to_str()) {
                Some("info") => {}
                Some("pack") => {
                    for file in entries(&entry)? {
                        link_into(&file, &packs)?;
                    }
                }
                _ => link_into(&entry, &scratch.0)?,
            }
        }
        Ok(())
    }

    /// Moves a pack made aside into the repository's store.
    fn keep_pack(&self, (_scratch, made): (Scratch, Vec<PathBuf>)) -> Result<(), GitError> {
        let kept = self.git_dir.join("objects").join("pack");
        fs::create_dir_all(&kept).map_err(io("create", &kept))?;
        // The index last: git reads a pack only once its index is there.
        let (indexes, others): (Vec<_>, Vec<_>) =
            made.into_iter().partition(|f| f.extension().is_some_and(|e| e == "idx"));
        for file in others.iter().chain(&indexes) {
            let Some(name) = file.file_name() else { continue };
            let to = kept.join(name);
            // A pack is named after its content: one that is there is this one.
            if !to.exists() {
                fs::rename(file, &to).map_err(io("move", file))?;
            }
        }
        Ok(())
    }

    /// Advances the main branch to `tip` if it still is at `expected_main`.
    pub fn fast_forward(&self, tip: &str, expected_main: &str) -> Result<FfOutcome, GitError> {
        let tip = self.commit_id(tip)?;
        if self.main_sha()? != expected_main {
            return Ok(FfOutcome::MainMoved);
        }
        let main = self.main_ref();
        let head = git(&self.root).args(["symbolic-ref", "--quiet", "HEAD"]).output()?;
        let on_main = String::from_utf8_lossy(&head.stdout).trim() == main;
        let call = if on_main {
            let files = self.dirty_among(&self.changed_files(expected_main, &tip)?)?;
            if !files.is_empty() {
                return Ok(FfOutcome::MainDirty { files });
            }
            git(&self.root).args([
                "-c",
                "merge.autoStash=false",
                "-c",
                "submodule.recurse=false",
                "merge",
                "--ff-only",
                "--no-overwrite-ignore",
                "--quiet",
                &tip,
            ])
        } else {
            // `update-ref` would move the branch anywhere.
            let ancestor = git(&self.root)
                .args(["merge-base", "--is-ancestor", expected_main, &tip])
                .output()?;
            if ancestor.code != Some(0) {
                return Ok(FfOutcome::MainMoved);
            }
            git(&self.root).args(["update-ref", &main, &tip, expected_main])
        };
        match call.run() {
            Ok(_) => Ok(FfOutcome::Advanced { sha: tip }),
            Err(_) if self.main_sha()? != expected_main => Ok(FfOutcome::MainMoved),
            Err(error) => Err(error),
        }
    }

    /// Removes the card's worktree and store, and its branch when asked. What the repository needs
    /// of the store, and the objects of a branch that is kept, are packed into it first: when that
    /// fails, nothing is removed.
    pub fn cleanup(&self, ws: &Workspace, delete_branch: bool) -> Result<(), GitError> {
        let tip = self.tip(ws.card)?;
        if ws.objects.exists() {
            self.keep_objects(&ws.objects)?;
        }
        if let Some(tip) = &tip
            && !delete_branch
            && ws.objects.exists()
        {
            self.import(tip)?;
        }
        remove_tree(&ws.admin)?;
        self.discard(&ws.path)?;
        let name = format!("refs/heads/{}", ws.branch);
        if !delete_branch {
            // Its entries name commits that only the store holds: git would call them broken.
            remove_tree(&self.card_logs().join(ws.card.to_string()))?;
        } else if tip.is_some() || self.card_refs().join(ws.card.to_string()).is_symlink() {
            // `--no-deref`: an agent can make its branch a link to the main one.
            git(&self.root).args(["update-ref", "--no-deref", "-d", &name]).run()?;
        }
        self.remove_alternate(&ws.objects)?;
        remove_tree(&ws.objects)?;
        // A `git gc` that ran while the card lived may have written commits of the store in it.
        let info = self.git_dir.join("objects").join("info");
        if info.join("commit-graph").exists() || info.join("commit-graphs").exists() {
            git(&self.root).args(["commit-graph", "write", "--reachable"]).run()?;
        }
        Ok(())
    }

    /// The cards that still have a store under `objects_root`, or a line for one in the alternates
    /// file. Git cannot tell which of them are finished: the caller decides.
    pub fn orphan_stores(&self, objects_root: &Path) -> Result<Vec<i64>, GitError> {
        let mut cards = BTreeSet::new();
        for line in self.alternate_lines()? {
            let path = Path::new(std::ffi::OsStr::from_bytes(&line));
            if path.parent() == Some(objects_root) {
                cards.extend(card_of(path));
            }
        }
        if objects_root.exists() {
            let stores = entries(objects_root)?;
            cards.extend(stores.iter().filter(|p| p.is_dir()).filter_map(|p| card_of(p)));
        }
        Ok(cards.into_iter().collect())
    }

    /// The address of a remote as git would use it; `None` when there is no remote of this name.
    pub fn remote_address(&self, name: &str) -> Result<Option<String>, GitError> {
        let remotes = git(&self.root).args(["remote"]).run()?;
        if !remotes.split(|b| *b == b'\n').any(|line| line == name.as_bytes()) {
            return Ok(None);
        }
        git(&self.root).args(["remote", "get-url", "--", name]).line().map(Some)
    }

    /// How many commits the local main branch holds that the remote's lacked at the last fetch;
    /// none when it was never fetched. No network.
    pub fn unpushed(&self, remote: &str) -> Result<Option<u32>, GitError> {
        let tracking = self.tracking_ref(remote);
        let known =
            git(&self.root).args(["rev-parse", "--verify", "--quiet", &tracking]).output()?;
        if known.code != Some(0) {
            return Ok(None);
        }
        let range = format!("{tracking}..{}", self.main_ref());
        let count = git(&self.root).args(["rev-list", "--count", &range]).line()?;
        count.parse().map(Some).map_err(|_| GitError::Command {
            args: format!("rev-list --count {range}"),
            code: Some(0),
            stderr: count,
        })
    }

    /// Fetches the remote's main branch and fast-forwards the local one to it.
    /// Checks first that the local main is an ancestor; ahead or diverged: MainMoved.
    pub fn follow_remote_main(&self, remote: &str) -> Result<FfOutcome, GitError> {
        let tracking = self.tracking_ref(remote);
        let refspec = format!("+{}:{tracking}", self.main_ref());
        self.reaching(["fetch", "--no-tags", "--no-recurse-submodules", "--", remote, &refspec])
            .run()?;
        let theirs = self.commit_id(&tracking)?;
        let ours = self.main_sha()?;
        if ours == theirs {
            return Ok(FfOutcome::Advanced { sha: theirs });
        }
        // `fast_forward` answers `Advanced` for a main branch that is ahead.
        if !self.is_ancestor(&ours, &theirs)? {
            return Ok(FfOutcome::MainMoved);
        }
        self.fast_forward(&theirs, &ours)
    }

    /// Makes `branch` on the remote at `tip`; an error when it is there with another.
    /// Runs with `--no-follow-tags --recurse-submodules=no`.
    pub fn push_branch(&self, remote: &str, tip: &str, branch: &str) -> Result<(), GitError> {
        let name = format!("refs/heads/{branch}");
        let there = self.reaching(["ls-remote", "--", remote, &name]).run()?;
        // A line is `<id>\t<ref>`; a plain push would move a branch that is behind `tip`.
        let held = String::from_utf8_lossy(&there)
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .find(|(_, found)| *found == name)
            .map(|(id, _)| id.to_owned());
        match held {
            Some(held) if held == tip => Ok(()),
            Some(held) => Err(GitError::Command {
                args: format!("push {remote} {tip}:{name}"),
                code: Some(1),
                stderr: format!("! [rejected] {branch} is already there, at {held}"),
            }),
            None => {
                let refspec = format!("{tip}:{name}");
                let flags = ["--no-follow-tags", "--recurse-submodules=no"];
                self.reaching(["push", flags[0], flags[1], "--", remote, &refspec]).run()?;
                Ok(())
            }
        }
    }

    /// True when the local main branch holds `sha`; a commit that is not here is false.
    pub fn main_holds(&self, sha: &str) -> Result<bool, GitError> {
        let commit = format!("{sha}^{{commit}}");
        let here = git(&self.root).args(["cat-file", "-e", &commit]).output()?;
        if here.code != Some(0) {
            return Ok(false);
        }
        self.is_ancestor(sha, &self.main_ref())
    }

    fn is_ancestor(&self, one: &str, other: &str) -> Result<bool, GitError> {
        let out = git(&self.root).args(["merge-base", "--is-ancestor", one, other]).output()?;
        match out.code {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            code => Err(GitError::Command {
                args: format!("merge-base --is-ancestor {one} {other}"),
                code,
                stderr: out.stderr,
            }),
        }
    }

    fn reaching<'a>(&self, args: impl IntoIterator<Item = &'a str>) -> run::Git {
        git(&self.root).args(args).remote(Duration::from_secs(REMOTE_SECS))
    }

    fn tracking_ref(&self, remote: &str) -> String {
        format!("refs/remotes/{remote}/{}", self.main_branch)
    }

    fn main_ref(&self) -> String {
        format!("refs/heads/{}", self.main_branch)
    }

    fn card_refs(&self) -> PathBuf {
        self.git_dir.join("refs").join("heads").join("card")
    }

    fn card_logs(&self) -> PathBuf {
        self.git_dir.join("logs").join("refs").join("heads").join("card")
    }

    fn commit_id(&self, rev: &str) -> Result<String, GitError> {
        let commit = format!("{rev}^{{commit}}");
        git(&self.root).args(["rev-parse", "--verify", "--end-of-options", &commit]).line()
    }

    fn has_identity(&self) -> Result<bool, GitError> {
        for key in ["user.name", "user.email"] {
            let out = git(&self.root).args(["config", "--get", key]).output()?;
            if out.stdout.trim_ascii().is_empty() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The admin folders registered for the worktree at `path`.
    fn admins_of(&self, path: &Path) -> Result<Vec<PathBuf>, GitError> {
        let all = self.git_dir.join("worktrees");
        if !all.exists() {
            return Ok(Vec::new());
        }
        // git writes the resolved path.
        let resolved = match (path.parent().map(fs::canonicalize), path.file_name()) {
            (Some(Ok(parent)), Some(name)) => parent.join(name),
            _ => path.to_owned(),
        };
        let link = resolved.join(".git");
        let mut found = Vec::new();
        for admin in entries(&all)? {
            if read_link_file(&admin.join("gitdir")).as_deref() == Some(link.as_path()) {
                found.push(admin);
            }
        }
        Ok(found)
    }

    /// Writes the files that tie the worktree to the repository back to what they must be. All of
    /// them are in folders an agent writes.
    fn restore_links(&self, ws: &Workspace) -> Result<(), GitError> {
        let held = hold_links();
        fs::create_dir_all(&ws.admin).map_err(io("create", &ws.admin))?;
        replace(&ws.path.join(".git"), &[b"gitdir: ".as_slice(), &line_of(&ws.admin)].concat())?;
        replace(&ws.admin.join("commondir"), b"../..\n")?;
        replace(&ws.admin.join("gitdir"), &line_of(&ws.path.join(".git")))?;
        // From here on the folder is one `prune` keeps.
        drop(held);
        let head = ws.admin.join("HEAD");
        // A rebase under way keeps its own `HEAD`: only a missing one is written.
        if !head.symlink_metadata().is_ok_and(|m| m.is_file()) {
            replace(&head, format!("ref: refs/heads/{}\n", ws.branch).as_bytes())?;
        }
        let index = ws.admin.join("index");
        if !index.symlink_metadata().is_ok_and(|m| m.is_file()) {
            remove_tree(&index)?;
            // Run from the root: it fills the index and does not look at the worktree.
            git(&self.root)
                .env("GIT_INDEX_FILE", &index)
                .args(["read-tree", &format!("refs/heads/{}", ws.branch)])
                .run()?;
        }
        Ok(())
    }

    fn add_worktree(&self, ws: &Workspace) -> Result<(), GitError> {
        let _held = hold_links();
        // Another worktree may have taken the card's admin name: leave it alone.
        if let Some(link) = read_link_file(&ws.admin.join("gitdir"))
            && let Some(other) = link.parent()
            && other != ws.path
            && admin_of(other).is_ok_and(|admin| admin == ws.admin)
        {
            return Err(GitError::Command {
                args: "worktree add".to_owned(),
                code: None,
                stderr: format!("{} belongs to {}", ws.admin.display(), other.display()),
            });
        }
        for admin in self.admins_of(&ws.path)? {
            remove_tree(&admin)?;
        }
        remove_tree(&ws.admin)?;
        self.refuse_held(ws)?;
        git(&self.root).args(["worktree", "add"]).arg(&ws.path).arg(&ws.branch).run()?;
        let made = admin_of(&ws.path)?;
        if made != ws.admin {
            return Err(GitError::Command {
                args: "worktree add".to_owned(),
                code: Some(0),
                stderr: format!("the admin folder is {}", made.display()),
            });
        }
        Ok(())
    }

    fn refuse_held(&self, ws: &Workspace) -> Result<(), GitError> {
        let out = git(&self.root).args(["worktree", "list", "--porcelain", "-z"]).run()?;
        let wanted = format!("branch refs/heads/{}", ws.branch);
        let mut holder = PathBuf::new();
        for field in out.split(|b| *b == 0) {
            if let Some(path) = field.strip_prefix(b"worktree ") {
                holder = PathBuf::from(std::ffi::OsStr::from_bytes(path));
            } else if field == wanted.as_bytes() && holder != ws.path {
                return Err(GitError::BranchHeld {
                    branch: ws.branch.clone(),
                    holder: holder.display().to_string(),
                });
            }
        }
        Ok(())
    }

    /// The files among `files` that the main checkout holds modified, untracked or ignored.
    fn dirty_among(&self, files: &[String]) -> Result<Vec<String>, GitError> {
        let mut dirty = Vec::new();
        for some in files.chunks(PATHS_PER_CALL) {
            let out = git(&self.root)
                .args(["--literal-pathspecs", "status", "--porcelain", "-z", "--no-renames"])
                .args(["--untracked-files=all", "--ignored", "--ignore-submodules=all", "--"])
                .args(some)
                .run()?;
            dirty.extend(
                nul_separated(&out).iter().filter_map(|entry| entry.get(3..).map(str::to_owned)),
            );
        }
        Ok(dirty)
    }

    fn alternates_file(&self) -> PathBuf {
        self.git_dir.join("objects").join("info").join("alternates")
    }

    fn alternate_lines(&self) -> Result<Vec<Vec<u8>>, GitError> {
        let content = read_or_empty(&self.alternates_file())?;
        Ok(content.split(|b| *b == b'\n').filter(|l| !l.is_empty()).map(<[u8]>::to_vec).collect())
    }

    fn add_alternate(&self, store: &Path) -> Result<(), GitError> {
        let _held = ALTERNATES.lock().unwrap_or_else(PoisonError::into_inner);
        let mut lines = self.alternate_lines()?;
        let line = store.as_os_str().as_bytes();
        if lines.iter().any(|l| l == line) {
            return Ok(());
        }
        lines.push(line.to_vec());
        self.write_alternates(&lines)
    }

    fn remove_alternate(&self, store: &Path) -> Result<(), GitError> {
        let _held = ALTERNATES.lock().unwrap_or_else(PoisonError::into_inner);
        let mut lines = self.alternate_lines()?;
        let before = lines.len();
        lines.retain(|l| l != store.as_os_str().as_bytes());
        if lines.len() == before { Ok(()) } else { self.write_alternates(&lines) }
    }

    /// Replaced in one rename: a `git` of the user never reads half a file.
    fn write_alternates(&self, lines: &[Vec<u8>]) -> Result<(), GitError> {
        let file = self.alternates_file();
        if lines.is_empty() {
            return remove_tree(&file);
        }
        let content: Vec<u8> = lines.iter().flat_map(|l| [l.as_slice(), b"\n"].concat()).collect();
        let info = self.git_dir.join("objects").join("info");
        fs::create_dir_all(&info).map_err(io("create", &info))?;
        let new = info.join("alternates.wzdr");
        fs::write(&new, content).map_err(io("write", &new))?;
        fs::rename(&new, &file).map_err(io("replace", &file))
    }
}

/// A folder for one pack or one look, deleted when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(git_dir: &Path) -> Result<Scratch, GitError> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = git_dir.join(format!("wzdr-import-{}-{count}", std::process::id()));
        remove_tree(&path)?;
        fs::create_dir(&path).map_err(io("create", &path))?;
        Ok(Scratch(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // What stays is inside `.git` and harms nothing.
        let _ = remove_tree(&self.0);
    }
}

/// A failure of `git` itself on the objects, as opposed to a `git` that could not run.
fn corrupt(error: GitError) -> GitError {
    match error {
        GitError::Command { code: Some(_), stderr, .. } => {
            GitError::Corrupt(stderr.trim_end().to_owned())
        }
        other => other,
    }
}

fn io<'a>(what: &'a str, path: &'a Path) -> impl FnOnce(std::io::Error) -> GitError + 'a {
    move |error| GitError::Command {
        args: format!("{what} {}", path.display()),
        code: None,
        stderr: error.to_string(),
    }
}

fn path_of(line: &[u8]) -> PathBuf {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    PathBuf::from(std::ffi::OsStr::from_bytes(line))
}

fn line_of(path: &Path) -> Vec<u8> {
    [path.as_os_str().as_bytes(), b"\n"].concat()
}

fn nul_separated(out: &[u8]) -> Vec<String> {
    out.split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

/// The folder that holds the store of every card, this one's among them.
fn stores_of(ws: &Workspace) -> PathBuf {
    ws.objects.parent().unwrap_or(&ws.objects).to_owned()
}

/// The card a store path is for: its last component is `card-<n>`.
fn card_of(store: &Path) -> Option<i64> {
    store.file_name()?.to_str()?.strip_prefix("card-")?.parse().ok()
}

fn read_or_empty(file: &Path) -> Result<Vec<u8>, GitError> {
    match fs::read(file) {
        Ok(content) => Ok(content),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(io("read", file)(e)),
    }
}

/// The path a git link file holds. Only a plain file is read: an agent could put a pipe or a link.
fn read_link_file(file: &Path) -> Option<PathBuf> {
    if !file.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() < 64 * 1024) {
        return None;
    }
    let content = fs::read(file).ok()?;
    Some(path_of(content.strip_prefix(b"gitdir: ").unwrap_or(&content)))
}

/// The admin folder the `.git` file of a worktree names.
fn admin_of(worktree: &Path) -> Result<PathBuf, GitError> {
    let link = worktree.join(".git");
    read_link_file(&link).ok_or_else(|| io("read", &link)(ErrorKind::InvalidData.into()))
}

/// Puts a plain file at `path`, replacing whatever is there without following it.
fn replace(path: &Path, content: &[u8]) -> Result<(), GitError> {
    remove_tree(path)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(io("create", path))?;
    file.write_all(content).map_err(io("write", path))
}

fn has_content(dir: &Path) -> Result<bool, GitError> {
    match fs::read_dir(dir) {
        Ok(mut entries) => Ok(entries.next().is_some()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(io("read", dir)(e)),
    }
}

fn entries(dir: &Path) -> Result<Vec<PathBuf>, GitError> {
    let read = fs::read_dir(dir).map_err(io("read", dir))?;
    read.map(|e| e.map(|e| e.path()).map_err(io("read", dir))).collect()
}

fn link_into(target: &Path, dir: &Path) -> Result<(), GitError> {
    let Some(name) = target.file_name() else { return Ok(()) };
    match std::os::unix::fs::symlink(target, dir.join(name)) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => Err(io("link", target)(e)),
        _ => Ok(()),
    }
}

/// Deletes a file, a link or a folder; what is not there is already deleted. A link is never
/// followed. Folders a build left read-only are made writable first.
fn remove_tree(path: &Path) -> Result<(), GitError> {
    let Ok(meta) = path.symlink_metadata() else { return Ok(()) };
    let result = if !meta.is_dir() {
        fs::remove_file(path)
    } else {
        fs::remove_dir_all(path).or_else(|_| {
            make_writable(path);
            fs::remove_dir_all(path)
        })
    };
    match result {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(io("remove", path)(e)),
        _ => Ok(()),
    }
}

/// Best effort: the removal that follows reports what is still refused.
fn make_writable(dir: &Path) {
    let Ok(meta) = dir.symlink_metadata() else { return };
    if !meta.is_dir() {
        return;
    }
    let mut permissions = meta.permissions();
    permissions.set_mode(permissions.mode() | 0o700);
    let _ = fs::set_permissions(dir, permissions);
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        make_writable(&entry.path());
    }
}
