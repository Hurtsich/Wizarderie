//! The steps of a merge: rebase, import, fast-forward, clean-up.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use wzdr_git::{Detached, FfOutcome, GitError, RebaseOutcome, Repo, Workspace};

struct Fixture {
    _tmp: Option<tempfile::TempDir>,
    dir: PathBuf,
    root: PathBuf,
}

impl Fixture {
    /// A repository on `main` with one commit.
    fn new() -> Fixture {
        let tmp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        let root = dir.join("repo");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(dir.join("home")).unwrap();
        let fixture = Fixture { _tmp: Some(tmp), dir, root };
        fixture.git(&fixture.root, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "user"),
            ("user.email", "user@wzdr.invalid"),
            ("commit.gpgsign", "false"),
        ] {
            fixture.git(&fixture.root, &["config", key, value]);
        }
        fixture.commit(&fixture.root, "a.txt", "one\n");
        fixture
    }

    fn command(&self, dir: &Path) -> Command {
        let mut command = Command::new("git");
        for (name, _) in std::env::vars_os() {
            if name.as_encoded_bytes().starts_with(b"GIT_") {
                command.env_remove(name);
            }
        }
        command.env("HOME", self.dir.join("home")).env("LC_ALL", "C").current_dir(dir);
        command
    }

    fn try_git(&self, dir: &Path, args: &[&str]) -> Output {
        self.command(dir).args(args).output().unwrap()
    }

    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let out = self.try_git(dir, args);
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
    }

    fn commit(&self, dir: &Path, file: &str, content: &str) -> String {
        fs::write(dir.join(file), content).unwrap();
        self.git(dir, &["add", "-f", file]);
        self.git(dir, &["commit", "-q", "-m", file]);
        self.git(dir, &["rev-parse", "HEAD"])
    }

    /// A commit made the way a sandboxed agent makes it: its objects land in the card's store.
    fn agent_commit(&self, repo: &Repo, ws: &Workspace, file: &str, content: &str) -> String {
        fs::write(ws.path.join(file), content).unwrap();
        let env = repo.work_mounts(ws, "worker").env;
        for args in [&["add", "-f", file][..], &["commit", "-q", "-m", file]] {
            let out = self.command(&ws.path).envs(env.clone()).args(args).output().unwrap();
            assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        }
        self.git(&ws.path, &["rev-parse", "HEAD"])
    }

    /// An opened repository with card 7 prepared.
    fn card(&self) -> (Repo, Workspace) {
        let repo = Repo::open(&self.root, "main").unwrap();
        repo.ensure_excluded().unwrap();
        let ws = repo.workspace(7, &self.dir.join("home/objects"));
        repo.prepare(&ws).unwrap();
        (repo, ws)
    }

    fn merge_tree(&self, repo: &Repo, sha: &str) -> Detached {
        repo.detach(&self.dir.join("home/merge/merge-7"), sha).unwrap()
    }

    /// Runs `check` with the alternates file moved out of the way.
    fn without_stores<T>(&self, check: impl FnOnce() -> T) -> T {
        let line = self.root.join(".git/objects/info/alternates");
        let aside = self.dir.join("alternates.aside");
        fs::rename(&line, &aside).unwrap();
        let result = check();
        fs::rename(&aside, &line).unwrap();
        result
    }

    fn reads(&self, tip: &str) -> bool {
        self.try_git(&self.root, &["rev-list", "--objects", tip]).status.success()
    }
}

fn rebased(repo: &Repo, tree: &Detached) -> String {
    match repo.rebase(tree).unwrap() {
        RebaseOutcome::Rebased { tip } => tip,
        other => panic!("{other:?}"),
    }
}

/// Every file and link under `dir`, with its size.
fn files(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    let mut left = vec![dir.to_owned()];
    while let Some(next) = left.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            let meta = path.symlink_metadata().unwrap();
            if meta.is_dir() {
                left.push(path);
            } else {
                found.push((path, meta.len()));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn t07_rebase_gives_a_new_tip_or_names_the_conflict() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let tip = f.agent_commit(&repo, &ws, "a.txt", "agent\n");
    f.commit(&f.root, "other.txt", "main\n");

    let tree = f.merge_tree(&repo, &tip);
    assert_eq!(tree.sha, tip);
    let new = rebased(&repo, &tree);
    assert_ne!(new, tip);
    assert_eq!(f.git(&f.root, &["rev-parse", &format!("{new}^")]), repo.main_sha().unwrap());
    // The branch is the author's: the rebase happened beside it.
    assert_eq!(repo.tip(7).unwrap(), Some(tip.clone()));

    f.commit(&f.root, "a.txt", "main\n");
    let tree = f.merge_tree(&repo, &tip);
    assert_eq!(
        repo.rebase(&tree).unwrap(),
        RebaseOutcome::Conflict { files: vec!["a.txt".into()] }
    );
    assert_eq!(f.git(&tree.path, &["status", "--porcelain"]), "");
    assert!(!tree.admin.join("rebase-merge").exists());
    assert_eq!(f.git(&tree.path, &["rev-parse", "HEAD"]), tip);
}

#[test]
fn t08_an_imported_tip_is_complete_without_the_store() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let tip = f.agent_commit(&repo, &ws, "work.txt", "done\n");
    f.commit(&f.root, "other.txt", "main\n");
    let main = repo.main_sha().unwrap();
    let new = rebased(&repo, &f.merge_tree(&repo, &tip));
    assert!(!f.without_stores(|| f.reads(&new)), "the premise: some objects are in the store only");

    repo.import(&new).unwrap();
    repo.import(&new).unwrap();
    assert_eq!(repo.fast_forward(&new, &main).unwrap(), FfOutcome::Advanced { sha: new.clone() });

    assert!(f.without_stores(|| f.reads(&new)));
    assert_eq!(repo.main_sha().unwrap(), new);
    assert_eq!(fs::read_to_string(f.root.join("work.txt")).unwrap(), "done\n");
    let left = fs::read_dir(f.root.join(".git")).unwrap();
    assert!(left.map(|e| e.unwrap().file_name()).all(|n| !n.to_string_lossy().starts_with("wzdr")));
}

#[test]
fn t09_fast_forward_refuses_a_moved_or_dirty_main() {
    let f = Fixture::new();
    fs::write(f.root.join(".git/info/exclude"), "secret.env\n").unwrap();
    let stale = Repo::open(&f.root, "main").unwrap().main_sha().unwrap();
    f.commit(&f.root, "b.txt", "two\n");
    let (repo, ws) = f.card();
    let main = repo.main_sha().unwrap();
    f.agent_commit(&repo, &ws, "a.txt", "agent\n");
    f.agent_commit(&repo, &ws, "new.txt", "agent\n");
    let tip = f.agent_commit(&repo, &ws, "secret.env", "agent\n");
    repo.import(&tip).unwrap();

    assert_eq!(repo.fast_forward(&tip, &stale).unwrap(), FfOutcome::MainMoved);
    assert_eq!(repo.main_sha().unwrap(), main);

    // A modified file, an untracked one and an ignored one that the card would overwrite.
    for (file, content) in [("a.txt", "mine\n"), ("new.txt", "mine\n"), ("secret.env", "mine\n")] {
        let path = f.root.join(file);
        let before = fs::read_to_string(&path).ok();
        fs::write(&path, content).unwrap();
        let outcome = repo.fast_forward(&tip, &main).unwrap();
        assert_eq!(outcome, FfOutcome::MainDirty { files: vec![file.into()] });
        assert_eq!(repo.main_sha().unwrap(), main);
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
        match before {
            Some(old) => fs::write(&path, old).unwrap(),
            None => fs::remove_file(&path).unwrap(),
        }
    }

    // A change to a file the card leaves alone does not hold the merge.
    fs::write(f.root.join("b.txt"), "mine\n").unwrap();
    assert!(matches!(repo.fast_forward(&tip, &main).unwrap(), FfOutcome::Advanced { .. }));
    assert_eq!(fs::read_to_string(f.root.join("b.txt")).unwrap(), "mine\n");
}

#[test]
fn t10_fast_forward_moves_a_main_branch_that_is_not_checked_out() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let main = repo.main_sha().unwrap();
    let tip = f.agent_commit(&repo, &ws, "a.txt", "agent\n");
    repo.import(&tip).unwrap();
    f.git(&f.root, &["switch", "-q", "-c", "other"]);
    fs::write(f.root.join("a.txt"), "mine\n").unwrap();

    assert_eq!(repo.fast_forward(&tip, &main).unwrap(), FfOutcome::Advanced { sha: tip.clone() });
    assert_eq!(repo.main_sha().unwrap(), tip);
    assert_eq!(fs::read_to_string(f.root.join("a.txt")).unwrap(), "mine\n");
    assert_eq!(f.git(&f.root, &["rev-parse", "HEAD"]), main);

    // A commit that does not descend from the branch is not a fast-forward.
    assert_eq!(repo.fast_forward(&main, &tip).unwrap(), FfOutcome::MainMoved);
    assert_eq!(repo.main_sha().unwrap(), tip);
}

#[test]
fn t11_cleanup_after_a_host_gc_leaves_a_sound_repository() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let tip = f.agent_commit(&repo, &ws, "work.txt", "done\n");
    f.git(&f.root, &["gc", "-q"]);
    assert!(f.root.join(".git/objects/info/commit-graph").is_file(), "the premise");
    // `main` moves: the rebase replaces the commit the graph names, which stays in the store only.
    f.commit(&f.root, "other.txt", "main\n");
    let main = repo.main_sha().unwrap();
    let tree = f.merge_tree(&repo, &tip);
    let new = rebased(&repo, &tree);
    repo.import(&new).unwrap();
    assert!(matches!(repo.fast_forward(&new, &main).unwrap(), FfOutcome::Advanced { .. }));
    repo.discard(&tree.path).unwrap();

    repo.cleanup(&ws, true).unwrap();
    f.git(&f.root, &["fsck", "--connectivity-only"]);
    assert_eq!(repo.tip(7).unwrap(), None);
    assert!(!ws.path.exists() && !ws.admin.exists() && !ws.objects.exists());
    assert!(!f.root.join(".git/objects/info/alternates").exists());
    assert!(!f.root.join(".git/logs/refs/heads/card/7").exists());
    assert_eq!(f.git(&f.root, &["worktree", "list"]).lines().count(), 1);
    repo.cleanup(&ws, true).unwrap();
}

#[test]
fn t12_a_kept_branch_outlives_the_store() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    f.agent_commit(&repo, &ws, "work.txt", "first\n");
    // The reflog then names a commit that nothing else holds.
    fs::write(ws.path.join("work.txt"), "second\n").unwrap();
    let env = repo.work_mounts(&ws, "worker").env;
    let out = f
        .command(&ws.path)
        .envs(env)
        .args(["commit", "-q", "-a", "--amend", "-m", "work"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let tip = repo.tip(7).unwrap().unwrap();

    repo.cleanup(&ws, false).unwrap();
    assert!(!ws.path.exists() && !ws.objects.exists());
    assert_eq!(repo.tip(7).unwrap(), Some(tip.clone()));
    assert!(f.reads(&tip));
    f.git(&f.root, &["fsck", "--connectivity-only"]);
    f.git(&f.root, &["gc", "-q"]);
    repo.cleanup(&ws, false).unwrap();
}

#[test]
fn t15_import_refuses_a_damaged_object_and_leaves_the_store() {
    type Damage = fn(&Path, &Path);
    let damages: [(&str, Damage); 3] = [
        ("truncated", |object, _| {
            let bytes = fs::read(object).unwrap();
            fs::write(object, &bytes[..bytes.len() / 2]).unwrap();
        }),
        // Well formed, but not the content its name promises: only hashing it again sees it.
        ("replaced", |object, other| {
            fs::copy(other, object).unwrap();
        }),
        ("removed", |object, _| fs::remove_file(object).unwrap()),
    ];
    for (name, damage) in damages {
        let f = Fixture::new();
        let (repo, ws) = f.card();
        let tip = f.agent_commit(&repo, &ws, "work.txt", &"line of work\n".repeat(50));
        let object = |rev: &str| {
            let id = f.git(&ws.path, &["rev-parse", rev]);
            ws.objects.join(&id[..2]).join(&id[2..])
        };
        // The other content is one the pack does not hold: `a.txt` as the main branch has it.
        let id = f.git(&ws.path, &["rev-parse", "HEAD:a.txt"]);
        let other = f.root.join(".git/objects").join(&id[..2]).join(&id[2..]);
        let blob = object("HEAD:work.txt");
        fs::set_permissions(&blob, fs::Permissions::from_mode(0o644)).unwrap();
        damage(&blob, &other);
        let before = files(&f.root.join(".git/objects"));

        let error = repo.import(&tip).expect_err(name);
        assert!(matches!(error, GitError::Corrupt(_)), "{name}: {error}");
        assert!(error.to_string().contains("git fsck --full"), "{name}: {error}");
        assert_eq!(files(&f.root.join(".git/objects")), before, "{name}");
        let left = fs::read_dir(f.root.join(".git")).unwrap();
        assert!(
            left.map(|e| e.unwrap().file_name()).all(|n| !n.to_string_lossy().starts_with("wzdr")),
            "{name}"
        );
        // A kept branch is not worth less than the store: nothing is removed.
        assert!(matches!(repo.cleanup(&ws, false), Err(GitError::Corrupt(_))), "{name}");
        assert!(ws.objects.is_dir() && ws.path.is_dir(), "{name}");
    }
}

#[test]
fn an_import_reads_the_users_own_alternate() {
    let f = Fixture::new();
    let shared = f.dir.join("shared");
    f.git(&f.dir, &["clone", "-q", "--shared", f.root.to_str().unwrap(), shared.to_str().unwrap()]);
    let borrower = Fixture { _tmp: None, dir: f.dir.clone(), root: shared };
    for (key, value) in [("user.name", "user"), ("user.email", "user@wzdr.invalid")] {
        borrower.git(&borrower.root, &["config", key, value]);
    }
    // The main branch's objects are in the repository this one borrows from.
    let (repo, ws) = borrower.card();
    let tip = borrower.agent_commit(&repo, &ws, "work.txt", "done\n");

    repo.import(&tip).unwrap();
    repo.cleanup(&ws, false).unwrap();
    borrower.git(&borrower.root, &["fsck", "--connectivity-only"]);
}

#[test]
fn an_import_does_not_lean_on_another_cards_store() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    f.agent_commit(&repo, &ws, "work.txt", "done\n");
    // Moved by hand, without an import: `main` now needs the store of card 7.
    f.git(&f.root, &["merge", "-q", "--ff-only", "card/7"]);
    let next = repo.workspace(8, &f.dir.join("home/objects"));
    repo.prepare(&next).unwrap();
    let tip = f.agent_commit(&repo, &next, "more.txt", "done\n");

    // Importing card 8 also packs what `main` lacked from card 7's store, and verifies both
    // without any card's store.
    repo.import(&tip).unwrap();
    assert!(f.without_stores(|| f.reads(&tip)));
    f.git(&f.root, &["fsck", "--full"]);
}

#[test]
fn an_import_refuses_a_missing_object_in_main_with_what_to_do() {
    let f = Fixture::new();
    let (repo, ws7) = f.card();
    let merged7 = land(&f, &repo, &ws7, "work-7.txt");
    f.git(&f.root, &["gc", "-q"]);
    let ws8 = repo.workspace(8, &f.dir.join("home/objects"));
    repo.prepare(&ws8).unwrap();
    let tip8 = f.agent_commit(&repo, &ws8, "work-8.txt", "work-8\n");

    let id = f.git(&f.root, &["rev-parse", &format!("{merged7}:work-7.txt")]);
    let blob = ws7.objects.join(&id[..2]).join(&id[2..]);
    fs::set_permissions(&blob, fs::Permissions::from_mode(0o644)).unwrap();
    fs::remove_file(&blob).unwrap();
    let before = files(&f.root.join(".git/objects"));

    let error = repo.import(&tip8).unwrap_err();
    assert!(matches!(error, GitError::Corrupt(_)), "{error}");
    assert!(error.to_string().contains("git fsck --full"), "{error}");
    assert_eq!(files(&f.root.join(".git/objects")), before);
}

#[test]
fn the_engine_runs_no_hook() {
    let f = Fixture::new();
    let marker = f.dir.join("marker");
    for hook in
        ["post-checkout", "post-merge", "pre-rebase", "post-rewrite", "reference-transaction"]
    {
        let script = f.root.join(".git/hooks").join(hook);
        let body = format!("#!/bin/sh\necho {hook} >> '{}'\n", marker.display());
        let mut child = Command::new("sh")
            .arg("-c")
            .arg("cat > \"$1\" && chmod 755 \"$1\"")
            .arg("_")
            .arg(&script)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(body.as_bytes()).unwrap();
        let status = child.wait().unwrap();
        assert!(status.success(), "failed to write hook {hook}: {status}");
    }
    f.git(&f.root, &["switch", "-q", "main"]);
    assert!(marker.exists(), "the premise: a plain git runs them");
    let (repo, ws) = f.card();
    let tip = f.agent_commit(&repo, &ws, "work.txt", "done\n");
    f.commit(&f.root, "other.txt", "main\n");
    let main = repo.main_sha().unwrap();
    fs::remove_file(&marker).unwrap();

    repo.prepare(&ws).unwrap();
    let new = rebased(&repo, &f.merge_tree(&repo, &tip));
    repo.import(&new).unwrap();
    repo.fast_forward(&new, &main).unwrap();
    repo.cleanup(&ws, true).unwrap();
    assert_eq!(fs::read_to_string(&marker).unwrap_or_default(), "");
}

#[test]
fn a_rebase_needs_no_identity_of_the_user() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let tip = f.agent_commit(&repo, &ws, "work.txt", "done\n");
    f.commit(&f.root, "other.txt", "main\n");
    let committer = |tip: &str| f.git(&f.root, &["log", "-1", "--format=%cn <%ce>", tip]);

    let new = rebased(&repo, &f.merge_tree(&repo, &tip));
    assert_eq!(committer(&new), "user <user@wzdr.invalid>");

    f.git(&f.root, &["config", "user.name", ""]);
    f.git(&f.root, &["config", "user.email", ""]);
    let new = rebased(&repo, &f.merge_tree(&repo, &tip));
    assert_eq!(committer(&new), "wzdr-merge <merge@wzdr.invalid>");
}

impl Fixture {
    /// git's own automatic collection as it is by default, in the foreground: a test must not race
    /// it, and the machine's configuration must not turn it off.
    fn collects_as_by_default(&self) {
        for (key, value) in
            [("gc.auto", "6700"), ("gc.autoPackLimit", "50"), ("gc.autoDetach", "false")]
        {
            self.git(&self.root, &["config", key, value]);
        }
    }

    fn packs(&self) -> usize {
        let dir = self.root.join(".git/objects/pack");
        let Ok(entries) = fs::read_dir(dir) else { return 0 };
        entries.filter(|e| e.as_ref().unwrap().path().extension() == Some("pack".as_ref())).count()
    }

    fn assert_sound(&self, commits: usize) {
        self.git(&self.root, &["fsck", "--full"]);
        assert_eq!(self.git(&self.root, &["log", "--format=%H", "main"]).lines().count(), commits);
    }
}

/// Every step of a merge but the clean-up.
fn land(f: &Fixture, repo: &Repo, ws: &Workspace, file: &str) -> String {
    let tip = f.agent_commit(repo, ws, file, &format!("{file}\n"));
    let main = repo.main_sha().unwrap();
    let tree = f.merge_tree(repo, &tip);
    let new = rebased(repo, &tree);
    repo.import(&new).unwrap();
    assert!(matches!(repo.fast_forward(&new, &main).unwrap(), FfOutcome::Advanced { .. }));
    repo.discard(&tree.path).unwrap();
    new
}

#[test]
fn more_merges_than_git_keeps_packs_leave_the_main_branch_whole() {
    const MERGES: usize = 55;
    let f = Fixture::new();
    f.collects_as_by_default();
    let repo = Repo::open(&f.root, "main").unwrap();
    repo.ensure_excluded().unwrap();
    for card in 1..=MERGES {
        let ws = repo.workspace(card as i64, &f.dir.join("home/objects"));
        repo.prepare(&ws).unwrap();
        land(&f, &repo, &ws, &format!("work-{card}.txt"));
        repo.cleanup(&ws, true).unwrap();
        f.git(&f.root, &["rev-parse", "--verify", "main^{tree}"]);
    }
    f.assert_sound(MERGES + 1);
    // The engine never collects: one pack a merge stays.
    assert_eq!(f.packs(), MERGES);

    // What bounds them: the user's own git collects, once no card's store is in the way.
    f.commit(&f.root, "mine.txt", "mine\n");
    assert!(f.packs() <= 2, "{}", f.packs());
    f.assert_sound(MERGES + 2);
}

#[test]
fn a_kept_worktree_survives_the_users_gc_before_its_clean_up() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let new = land(&f, &repo, &ws, "work.txt");
    f.git(&f.root, &["gc", "-q"]);
    assert!(!f.without_stores(|| f.reads(&new)), "the premise: the gc dropped what the store has");

    repo.cleanup(&ws, true).unwrap();
    assert!(!ws.objects.exists() && !ws.path.exists());
    f.assert_sound(2);
}

#[test]
fn a_kept_merged_card_after_a_gc_does_not_hold_up_another_cards_merge() {
    let f = Fixture::new();
    let (repo, ws7) = f.card();
    let merged7 = land(&f, &repo, &ws7, "work-7.txt");
    // Card 7 stays uncleaned (e.g. an uncommitted file), so its store stays in alternates.
    fs::write(ws7.path.join("uncommitted.txt"), "draft\n").unwrap();
    f.git(&f.root, &["gc", "-q"]);
    assert!(!f.without_stores(|| f.reads(&merged7)), "the premise: gc dropped card 7's objects");

    // Card 8 merges on top of main while card 7's store is still there.
    let ws8 = repo.workspace(8, &f.dir.join("home/objects"));
    repo.prepare(&ws8).unwrap();
    let tip8 = f.agent_commit(&repo, &ws8, "work-8.txt", "work-8\n");
    let main = repo.main_sha().unwrap();
    let tree8 = f.merge_tree(&repo, &tip8);
    let new8 = rebased(&repo, &tree8);
    repo.import(&new8).unwrap();
    assert!(matches!(repo.fast_forward(&new8, &main).unwrap(), FfOutcome::Advanced { .. }));
    repo.discard(&tree8.path).unwrap();

    // Neither main nor card 8 leans on card 7's store anymore.
    assert!(f.without_stores(|| f.reads(&new8)));
    repo.cleanup(&ws8, true).unwrap();
    f.assert_sound(3);

    // Cleaning card 7 later still leaves a sound repository.
    repo.cleanup(&ws7, true).unwrap();
    f.assert_sound(3);
}

#[test]
fn a_store_that_cannot_be_packed_is_kept() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let new = land(&f, &repo, &ws, "work.txt");
    f.git(&f.root, &["gc", "-q"]);
    let id = f.git(&f.root, &["rev-parse", &format!("{new}:work.txt")]);
    let blob = ws.objects.join(&id[..2]).join(&id[2..]);
    let sound = fs::read(&blob).unwrap();
    fs::set_permissions(&blob, fs::Permissions::from_mode(0o644)).unwrap();
    fs::write(&blob, &sound[..sound.len() / 2]).unwrap();

    let error = repo.cleanup(&ws, true).unwrap_err();
    assert!(matches!(error, GitError::Corrupt(_)), "{error}");
    assert!(ws.objects.is_dir() && ws.path.is_dir() && ws.admin.is_dir());
    assert!(repo.tip(7).unwrap().is_some());
    let alternates = fs::read_to_string(f.root.join(".git/objects/info/alternates")).unwrap();
    assert!(alternates.contains("card-7"), "{alternates}");

    // Repaired, it goes at the next try.
    fs::write(&blob, sound).unwrap();
    repo.cleanup(&ws, true).unwrap();
    assert!(!ws.objects.exists());
    f.assert_sound(2);
}

#[test]
fn a_clean_up_packs_what_the_user_uses_and_nothing_else() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    // A rebased card: its first commit is in the store only, and nobody's.
    let tip = f.agent_commit(&repo, &ws, "work.txt", "done\n");
    f.commit(&f.root, "other.txt", "main\n");
    let main = repo.main_sha().unwrap();
    let tree = f.merge_tree(&repo, &tip);
    let new = rebased(&repo, &tree);
    repo.import(&new).unwrap();
    repo.fast_forward(&new, &main).unwrap();
    repo.discard(&tree.path).unwrap();
    let packs = f.packs();
    repo.cleanup(&ws, true).unwrap();
    assert_eq!(f.packs(), packs, "an abandoned commit does not enter the repository");

    // Not merged: the user made a branch of one card and staged a file of it.
    let ws = repo.workspace(8, &f.dir.join("home/objects"));
    repo.prepare(&ws).unwrap();
    let theirs = f.agent_commit(&repo, &ws, "kept.txt", "kept\n");
    let other = repo.workspace(9, &f.dir.join("home/objects"));
    repo.prepare(&other).unwrap();
    f.git(&f.root, &["branch", "mine", &theirs]);
    f.agent_commit(&repo, &ws, "staged.txt", "staged\n");
    f.git(&f.root, &["checkout", "card/8", "--", "staged.txt"]);
    // What an agent can break of another card holds nothing up.
    let nowhere = format!("{}\n", "1".repeat(40));
    let broken = [f.root.join(".git/refs/heads/card/9"), other.admin.join("HEAD")];
    let sound = broken.clone().map(|file| fs::read(file).unwrap());
    for file in &broken {
        fs::write(file, &nowhere).unwrap();
    }

    repo.cleanup(&ws, true).unwrap();
    for (file, content) in broken.iter().zip(sound) {
        fs::write(file, content).unwrap();
    }
    f.git(&f.root, &["cat-file", "-e", ":staged.txt"]);
    assert!(f.reads("mine"));
    f.git(&f.root, &["fsck", "--full"]);
}

#[test]
fn what_only_a_reflog_of_the_user_holds_survives_the_clean_up() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    // A draft the card never delivered, and that the user happens to have stashed: git finds it in
    // the store and writes no copy.
    f.agent_commit(&repo, &ws, "a.txt", "draft\n");
    f.git(&ws.path, &["reset", "-q", "--hard", "main"]);
    // Another the user looked at: only the reflog of `HEAD` names it.
    let seen = f.agent_commit(&repo, &ws, "a.txt", "seen\n");
    f.git(&ws.path, &["reset", "-q", "--hard", "main"]);
    f.git(&f.root, &["checkout", "-q", "--detach", &seen]);
    f.git(&f.root, &["checkout", "-q", "main"]);
    let new = land(&f, &repo, &ws, "work.txt");
    // The merge undone: the reflog is what holds it.
    f.git(&f.root, &["reset", "-q", "--hard", "HEAD~1"]);
    for content in ["draft\n", "later\n"] {
        fs::write(f.root.join("a.txt"), content).unwrap();
        f.git(&f.root, &["stash", "push", "-q"]);
    }
    f.git(&f.root, &["gc", "-q"]);
    // An entry that names nothing any more holds nothing up.
    let log = f.root.join(".git/logs/HEAD");
    let mut lines = fs::read_to_string(&log).unwrap();
    let gone = "1".repeat(40);
    lines.push_str(&format!("{gone} {gone} user <user@wzdr.invalid> 0 +0000\tgone\n"));
    fs::write(&log, &lines).unwrap();

    repo.cleanup(&ws, true).unwrap();
    assert!(f.reads(&new));
    assert!(f.reads(&seen));
    f.git(&f.root, &["stash", "show", "-p", "stash@{1}"]);
    fs::write(
        &log,
        lines.lines().filter(|l| !l.contains(&gone)).collect::<Vec<_>>().join("\n") + "\n",
    )
    .unwrap();
    f.git(&f.root, &["fsck", "--full"]);
}

/// A bare repository that plays the forge, as `origin` of the fixture's repository.
fn forge(f: &Fixture) -> PathBuf {
    let bare = f.dir.join("forge.git");
    f.git(&f.dir, &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);
    f.git(&f.root, &["remote", "add", "origin", bare.to_str().unwrap()]);
    f.git(&f.root, &["push", "-q", "origin", "main"]);
    bare
}

/// A clone of the forge: what somebody merging there works in.
fn clone_of(f: &Fixture, bare: &Path, name: &str) -> PathBuf {
    let clone = f.dir.join(name);
    f.git(&f.dir, &["clone", "-q", bare.to_str().unwrap(), clone.to_str().unwrap()]);
    for (key, value) in [("user.name", "forge"), ("user.email", "forge@wzdr.invalid")] {
        f.git(&clone, &["config", key, value]);
    }
    f.git(&clone, &["config", "commit.gpgsign", "false"]);
    clone
}

#[test]
fn t04_a_push_never_replaces_a_branch_and_the_main_branch_follows_the_remote() {
    let f = Fixture::new();
    let bare = forge(&f);
    let repo = Repo::open(&f.root, "main").unwrap();
    assert_eq!(repo.remote_address("origin").unwrap().as_deref(), bare.to_str());
    assert_eq!(repo.remote_address("upstream").unwrap(), None);

    let first = repo.main_sha().unwrap();
    let second = f.commit(&f.root, "b.txt", "two\n");
    repo.push_branch("origin", &first, "card/1").unwrap();
    repo.push_branch("origin", &first, "card/1").unwrap();
    // `second` descends from `first`: a plain push of it would move the branch.
    let refused = repo.push_branch("origin", &second, "card/1").unwrap_err().to_string();
    assert!(refused.contains("[rejected]"), "{refused}");
    assert_eq!(f.git(&bare, &["rev-parse", "card/1"]), first);
    f.git(&f.root, &["reset", "-q", "--hard", &first]);

    let clone = clone_of(&f, &bare, "other");
    let landed = f.commit(&clone, "c.txt", "three\n");
    f.git(&clone, &["push", "-q", "origin", "main"]);
    let followed = repo.follow_remote_main("origin").unwrap();
    assert_eq!(followed, FfOutcome::Advanced { sha: landed.clone() });
    assert_eq!(repo.main_sha().unwrap(), landed);
    assert_eq!(repo.unpushed("origin").unwrap(), Some(0));
    assert!(repo.main_holds(&landed).unwrap());
    assert!(!repo.main_holds(&second).unwrap());
    assert!(!repo.main_holds("0123456789012345678901234567890123456789").unwrap());
}

#[test]
fn t15_following_a_remote_leaves_a_main_branch_that_is_ahead() {
    let f = Fixture::new();
    forge(&f);
    let repo = Repo::open(&f.root, "main").unwrap();
    let ahead = f.commit(&f.root, "b.txt", "two\n");
    assert_eq!(repo.follow_remote_main("origin").unwrap(), FfOutcome::MainMoved);
    assert_eq!(repo.main_sha().unwrap(), ahead);
    assert_eq!(repo.unpushed("origin").unwrap(), Some(1));
}

#[test]
fn t16_a_push_takes_no_tag_with_it() {
    let f = Fixture::new();
    let bare = forge(&f);
    f.git(&f.root, &["config", "push.followTags", "true"]);
    let tip = f.commit(&f.root, "b.txt", "two\n");
    f.git(&f.root, &["tag", "-a", "-m", "v9", "v9"]);
    let repo = Repo::open(&f.root, "main").unwrap();
    repo.push_branch("origin", &tip, "card/1").unwrap();
    assert_eq!(f.git(&bare, &["rev-parse", "card/1"]), tip);
    assert_eq!(f.git(&bare, &["tag", "--list"]), "");
}

#[test]
fn t14_a_card_merged_on_the_forge_each_way_survives_a_gc_and_the_clean_up() {
    for way in ["merge", "squash", "rebase"] {
        let f = Fixture::new();
        let bare = forge(&f);
        let (repo, ws) = f.card();
        f.agent_commit(&repo, &ws, "card.txt", "the card\n");
        let tip = f.agent_commit(&repo, &ws, "more.txt", "and more\n");
        let tree = f.merge_tree(&repo, &tip);
        let tip = match repo.rebase_reproducible(&tree).unwrap() {
            RebaseOutcome::Rebased { tip } => tip,
            other => panic!("{other:?}"),
        };
        repo.import(&tip).unwrap();
        repo.push_branch("origin", &tip, "card/7").unwrap();
        repo.discard(&tree.path).unwrap();

        let clone = clone_of(&f, &bare, "other");
        match way {
            "merge" => {
                f.git(&clone, &["merge", "-q", "--no-ff", "-m", "merge", "origin/card/7"]);
            }
            "squash" => {
                f.git(&clone, &["merge", "-q", "--squash", "origin/card/7"]);
                f.git(&clone, &["commit", "-q", "-m", "squash"]);
            }
            _ => {
                f.git(&clone, &["checkout", "-q", "-b", "theirs", "origin/card/7"]);
                f.git(&clone, &["rebase", "-q", "--force-rebase", "main"]);
                f.git(&clone, &["checkout", "-q", "main"]);
                f.git(&clone, &["merge", "-q", "--ff-only", "theirs"]);
            }
        }
        f.git(&clone, &["push", "-q", "origin", "main"]);

        f.git(&f.root, &["gc", "-q"]);
        let followed = repo.follow_remote_main("origin").unwrap();
        assert!(matches!(followed, FfOutcome::Advanced { .. }), "{way}: {followed:?}");
        repo.cleanup(&ws, true).unwrap();
        f.git(&f.root, &["fsck", "--connectivity-only"]);
        f.git(&f.root, &["rev-list", "--objects", "main"]);
    }
}
