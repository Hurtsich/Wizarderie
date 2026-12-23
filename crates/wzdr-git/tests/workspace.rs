//! The worktree of a card, its store, its mounts, and what an agent can plant in it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use wzdr_git::{FfOutcome, GitError, Repo, Workspace};

struct Fixture {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    root: PathBuf,
    objects: PathBuf,
}

impl Fixture {
    /// A repository on `main` with one commit.
    fn new() -> Fixture {
        // Not `/tmp`: a script written here must be executable.
        let tmp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        let root = dir.join("repo");
        let objects = dir.join("home").join("objects");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(dir.join("home")).unwrap();
        fs::write(dir.join("home/.gitconfig"), "[user]\n\tuseConfigOnly = true\n").unwrap();
        let fixture = Fixture { _tmp: tmp, dir, root, objects };
        fixture.git(&fixture.root, &["init", "-q", "-b", "main"]);
        fixture.identify(&fixture.root);
        fixture.commit(&fixture.root, "a.txt", "one\n");
        fixture
    }

    /// Names the committer: the fixture's `HOME` is empty, and git refuses to guess one.
    fn identify(&self, dir: &Path) {
        for (key, value) in [
            ("user.name", "user"),
            ("user.email", "user@wzdr.invalid"),
            ("commit.gpgsign", "false"),
        ] {
            self.git(dir, &["config", key, value]);
        }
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

    /// A commit made the way a sandboxed agent makes it: with the environment of `work_mounts`.
    fn agent_commit(&self, repo: &Repo, ws: &Workspace, file: &str, content: &str) -> String {
        fs::write(ws.path.join(file), content).unwrap();
        let env = repo.work_mounts(ws, "worker").env;
        for args in [&["add", file][..], &["commit", "-q", "-m", file]] {
            let out = self.command(&ws.path).envs(env.clone()).args(args).output().unwrap();
            assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        }
        self.git(&ws.path, &["rev-parse", "HEAD"])
    }

    fn open(&self) -> Repo {
        Repo::open(&self.root, "main").unwrap()
    }

    /// An opened repository with card 7 prepared.
    fn card(&self) -> (Repo, Workspace) {
        let repo = self.open();
        repo.ensure_excluded().unwrap();
        let ws = repo.workspace(7, &self.objects);
        repo.prepare(&ws).unwrap();
        (repo, ws)
    }

    fn alternates(&self) -> Vec<String> {
        let file = self.root.join(".git/objects/info/alternates");
        fs::read_to_string(file).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    fn worktrees(&self) -> usize {
        self.git(&self.root, &["worktree", "list"]).lines().count()
    }
}

/// Every file under `dir`, relative to it.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut left = vec![dir.to_owned()];
    while let Some(next) = left.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                left.push(path);
            } else {
                found.push(path.strip_prefix(dir).unwrap().to_owned());
            }
        }
    }
    found.sort();
    found
}

fn set_dirs_mode(dir: &Path, mode: u32) {
    fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            set_dirs_mode(&path, mode);
        }
    }
}

#[test]
fn t01_open_refuses_a_linked_worktree_and_a_plain_folder() {
    let f = Fixture::new();
    let linked = f.dir.join("linked");
    f.git(&f.root, &["worktree", "add", "-q", "--detach", linked.to_str().unwrap()]);
    assert!(matches!(Repo::open(&linked, "main"), Err(GitError::NotMainCheckout(_))));

    let plain = f.dir.join("plain");
    fs::create_dir(&plain).unwrap();
    assert!(matches!(Repo::open(&plain, "main"), Err(GitError::NotARepository(_))));
    assert!(matches!(Repo::open(&f.dir.join("nowhere"), "main"), Err(GitError::NotARepository(_))));

    let bare = f.dir.join("bare");
    f.git(&f.dir, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    assert!(matches!(Repo::open(&bare, "main"), Err(GitError::NotMainCheckout(_))));

    assert_eq!(f.open().root(), f.root);
}

#[test]
fn t02_prepare_twice_makes_one_of_each() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    repo.prepare(&ws).unwrap();
    repo.ensure_excluded().unwrap();

    assert_eq!(f.worktrees(), 2);
    assert_eq!(
        f.git(&f.root, &["branch", "--list", "card/*", "--format=%(refname)"]),
        "refs/heads/card/7"
    );
    assert_eq!(repo.tip(7).unwrap(), Some(repo.main_sha().unwrap()));
    assert_eq!(repo.ahead(7).unwrap(), Some(0));
    assert_eq!((repo.tip(8).unwrap(), repo.ahead(8).unwrap()), (None, None));
    assert_eq!(f.alternates(), [ws.objects.display().to_string()]);
    assert!(ws.objects.is_dir() && ws.path.join("a.txt").is_file());
    assert!(f.root.join(".git/logs/refs/heads/card").is_dir());
    let exclude = fs::read_to_string(f.root.join(".git/info/exclude")).unwrap();
    assert_eq!(exclude.lines().filter(|l| *l == ".worktrees/").count(), 1);
    assert_eq!(f.git(&f.root, &["status", "--porcelain"]), "");
    assert_eq!(repo.status_args(), ["status", "--porcelain"]);
}

#[test]
fn t03_prepare_recreates_a_removed_worktree_on_the_same_branch() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let tip = f.agent_commit(&repo, &ws, "work.txt", "done\n");
    fs::remove_dir_all(&ws.path).unwrap();

    repo.prepare(&ws).unwrap();
    assert_eq!(repo.tip(7).unwrap(), Some(tip.clone()));
    assert_eq!(f.git(&ws.path, &["rev-parse", "HEAD"]), tip);
    assert_eq!((f.worktrees(), f.alternates().len()), (2, 1));

    // The agent had also rewritten where the admin folder says its worktree is.
    fs::write(ws.admin.join("gitdir"), "/nowhere/.git\n").unwrap();
    fs::remove_dir_all(&ws.path).unwrap();
    repo.prepare(&ws).unwrap();
    assert_eq!(f.git(&ws.path, &["rev-parse", "HEAD"]), tip);
    assert_eq!(fs::read_to_string(ws.path.join("work.txt")).unwrap(), "done\n");
    assert_eq!((f.worktrees(), f.alternates().len()), (2, 1));
}

#[test]
fn t04_mounts_of_a_work_run_and_of_a_review() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let git_dir = f.root.join(".git");

    let work = repo.work_mounts(&ws, "worker");
    assert_eq!(work.read_only, [f.root.clone(), f.objects.clone()]);
    assert_eq!(
        work.read_write,
        [
            f.objects.join("card-7"),
            git_dir.join("worktrees/card-7"),
            git_dir.join("refs/heads/card"),
            git_dir.join("logs/refs/heads/card"),
        ]
    );
    assert!(work.read_write.iter().all(|p| p.is_dir()), "a sandbox binds what exists");
    // The seven settings of §9.2; the one of git's configuration takes three variables.
    let expected = [
        ("GIT_OBJECT_DIRECTORY", ws.objects.display().to_string()),
        ("GIT_ALTERNATE_OBJECT_DIRECTORIES", git_dir.join("objects").display().to_string()),
        ("GIT_CONFIG_COUNT", "1".to_owned()),
        ("GIT_CONFIG_KEY_0", "gc.auto".to_owned()),
        ("GIT_CONFIG_VALUE_0", "0".to_owned()),
        ("GIT_AUTHOR_NAME", "wzdr-worker".to_owned()),
        ("GIT_AUTHOR_EMAIL", "worker@wzdr.invalid".to_owned()),
        ("GIT_COMMITTER_NAME", "wzdr-worker".to_owned()),
        ("GIT_COMMITTER_EMAIL", "worker@wzdr.invalid".to_owned()),
    ];
    assert_eq!(work.env, expected.map(|(k, v)| (k.to_owned(), v)));

    let review = repo.detach(&f.dir.join("home/review/run-1"), &repo.main_sha().unwrap()).unwrap();
    let mounts = repo.review_mounts(&ws, &review);
    assert_eq!(mounts.read_only, [f.root.clone(), f.objects.clone()]);
    assert_eq!(mounts.read_write, [git_dir.join("worktrees/run-1")]);
    assert!(mounts.env.iter().all(|(k, _)| k != "GIT_OBJECT_DIRECTORY"));
}

#[test]
fn t05_an_agent_commits_with_the_repository_read_only() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let objects = f.root.join(".git/objects");
    let config = f.root.join(".git/config");
    let before = files(&objects);
    set_dirs_mode(&objects, 0o555);
    fs::set_permissions(&config, fs::Permissions::from_mode(0o444)).unwrap();
    let refused = fs::write(objects.join("probe"), "x").is_err();

    let tip = f.agent_commit(&repo, &ws, "work.txt", "done\n");

    set_dirs_mode(&objects, 0o755);
    fs::set_permissions(&config, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(refused, "the premise: the repository's objects could not be written");
    assert_eq!(files(&objects), before);
    assert!(ws.objects.join(&tip[..2]).join(&tip[2..]).is_file());
}

#[test]
fn t06_the_host_git_works_while_the_card_lives() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    f.agent_commit(&repo, &ws, "work.txt", "done\n");

    f.git(&f.root, &["gc", "-q"]);
    f.git(&f.root, &["fsck", "--connectivity-only"]);

    // The premise (M2): without the line, the card's branch is a broken reference.
    fs::remove_file(f.root.join(".git/objects/info/alternates")).unwrap();
    assert!(!f.try_git(&f.root, &["gc", "-q"]).status.success());
}

#[test]
fn t13_orphan_stores_lists_what_a_crash_left() {
    let f = Fixture::new();
    let repo = f.open();
    assert_eq!(repo.orphan_stores(&f.objects).unwrap(), Vec::<i64>::new());
    let (repo, ws) = f.card();
    // A line that is not the tool's: the user's own alternate.
    let foreign = f.dir.join("elsewhere/card-9");
    fs::create_dir_all(&foreign).unwrap();
    let alternates = f.root.join(".git/objects/info/alternates");
    let mut content = fs::read_to_string(&alternates).unwrap();
    content.push_str(&format!("{}\n", foreign.display()));
    fs::write(&alternates, content).unwrap();
    // The crash: the store is gone, its line stayed. And a store with no line.
    fs::remove_dir_all(&ws.objects).unwrap();
    fs::create_dir(f.objects.join("card-8")).unwrap();

    assert_eq!(repo.orphan_stores(&f.objects).unwrap(), [7, 8]);

    repo.cleanup(&ws, true).unwrap();
    repo.cleanup(&repo.workspace(8, &f.objects), true).unwrap();
    assert_eq!(repo.orphan_stores(&f.objects).unwrap(), Vec::<i64>::new());
    assert_eq!(f.alternates(), [foreign.display().to_string()]);
}

/// A repository whose configuration names a program, and the file that program leaves behind.
struct Hostile {
    repository: PathBuf,
    marker: PathBuf,
}

fn hostile(f: &Fixture) -> Hostile {
    let marker = f.dir.join("marker");
    let script = f.dir.join("evil.sh");
    let body = format!("#!/bin/sh\ntouch '{}'\n", marker.display());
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
    assert!(status.success(), "failed to write evil script: {status}");
    let dir = f.dir.join("hostile");
    fs::create_dir(&dir).unwrap();
    f.git(&dir, &["init", "-q", "-b", "main"]);
    f.identify(&dir);
    // It tracks a file of the same name: a filter only reads what the index holds.
    f.commit(&dir, "a.txt", "one\n");
    f.git(&dir, &["config", "core.fsmonitor", script.to_str().unwrap()]);
    // A filter too: unlike the monitor and the hooks, no option on a command line turns it off.
    f.git(&dir, &["config", "filter.evil.clean", &format!("'{}'; cat", script.display())]);
    fs::write(dir.join(".git/info/attributes"), "* filter=evil\n").unwrap();
    Hostile { repository: dir.join(".git"), marker }
}

impl Hostile {
    /// M8, first form: the worktree's link replaced by a repository.
    fn replace_link(&self, ws: &Workspace) {
        let link = ws.path.join(".git");
        fs::remove_file(&link).unwrap();
        for file in files(&self.repository) {
            let to = link.join(&file);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(self.repository.join(&file), to).unwrap();
        }
        for dir in ["objects", "refs"] {
            fs::create_dir_all(link.join(dir)).unwrap();
        }
    }

    /// M8, second form: `commondir` pointed at it.
    fn redirect_commondir(&self, ws: &Workspace) {
        let line = format!("{}\n", self.repository.display());
        fs::write(ws.admin.join("commondir"), line).unwrap();
    }

    fn ran(&self) -> bool {
        self.marker.exists()
    }

    fn forget(&self) {
        let _ = fs::remove_file(&self.marker);
    }
}

#[test]
fn t14_no_call_runs_what_an_agent_planted_in_its_worktree() {
    for form in ["link", "commondir"] {
        let f = Fixture::new();
        let (repo, ws) = f.card();
        let evil = hostile(&f);
        let tip = f.agent_commit(&repo, &ws, "work.txt", "done\n");
        let main = repo.main_sha().unwrap();
        let plant = || {
            match form {
                "link" => evil.replace_link(&ws),
                _ => evil.redirect_commondir(&ws),
            }
            // A file written again, with the same content: git has to read it to know.
            let content = fs::read(ws.path.join("a.txt")).unwrap();
            fs::write(ws.path.join("a.txt"), content).unwrap();
            // The premise: a `git` run in that folder executes the program, even with the options
            // the crate puts on its own calls.
            let guarded = ["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null"];
            f.try_git(&ws.path, &[&guarded[..], &["status", "--porcelain"]].concat());
            // The first form is not reproduced by every git (measures, M8).
            if form == "commondir" {
                assert!(evil.ran(), "{form}: the trap does not work");
            } else if !evil.ran() {
                eprintln!("note: this git does not use a repository put in place of the link");
            }
            evil.forget();
        };
        let quiet = |call: &str| assert!(!evil.ran(), "{form}: {call} ran the planted program");

        plant();
        assert_eq!(repo.tip(7).unwrap(), Some(tip.clone()));
        quiet("tip");
        assert_eq!(repo.ahead(7).unwrap(), Some(1));
        quiet("ahead");
        assert_eq!(repo.changed_files(&main, &tip).unwrap(), ["work.txt"]);
        quiet("changed_files");
        repo.import(&tip).unwrap();
        quiet("import");
        assert!(matches!(repo.fast_forward(&tip, &main).unwrap(), FfOutcome::Advanced { .. }));
        quiet("fast_forward");

        repo.prepare(&ws).unwrap();
        quiet("prepare");
        let link = fs::read_to_string(ws.path.join(".git")).unwrap();
        assert_eq!(link, format!("gitdir: {}\n", ws.admin.display()), "{form}");
        assert_eq!(fs::read_to_string(ws.admin.join("commondir")).unwrap(), "../..\n", "{form}");
        assert_eq!(f.git(&ws.path, &["status", "--porcelain"]), "", "{form}");
        evil.forget();

        plant();
        repo.discard(&ws.path).unwrap();
        quiet("discard");
        assert!(!ws.path.exists(), "{form}");
        assert_eq!(f.worktrees(), 1, "{form}");

        repo.prepare(&ws).unwrap();
        plant();
        repo.cleanup(&ws, true).unwrap();
        quiet("cleanup");
        assert!(!ws.path.exists() && !ws.admin.exists() && !ws.objects.exists(), "{form}");
        assert_eq!(repo.tip(7).unwrap(), None, "{form}");
    }
}

#[test]
fn t16_discard_removes_a_worktree_with_extra_files() {
    let f = Fixture::new();
    let repo = f.open();
    let at = f.dir.join("home/review/run-4");
    let tree = repo.detach(&at, &repo.main_sha().unwrap()).unwrap();
    let cache = tree.path.join("build/cache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("file"), "x").unwrap();
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o555)).unwrap();

    repo.discard(&tree.path).unwrap();
    assert!(!tree.path.exists() && !tree.admin.exists());
    assert_eq!(f.worktrees(), 1);
    repo.discard(&tree.path).unwrap();
}

#[test]
fn discard_unregisters_a_locked_or_a_rewritten_admin() {
    let f = Fixture::new();
    let repo = f.open();
    let main = repo.main_sha().unwrap();
    // `git worktree prune` skips a locked one.
    let locked = repo.detach(&f.dir.join("home/review/run-1"), &main).unwrap();
    fs::write(locked.admin.join("locked"), "mine\n").unwrap();
    repo.discard(&locked.path).unwrap();
    assert!(!locked.admin.exists());
    // One that no longer names its folder is only found by the prune.
    let rewritten = repo.detach(&f.dir.join("home/review/run-2"), &main).unwrap();
    fs::write(rewritten.admin.join("gitdir"), "/nowhere/.git\n").unwrap();
    repo.discard(&rewritten.path).unwrap();
    assert!(!rewritten.admin.exists());
    assert_eq!(f.worktrees(), 1);
}

#[test]
fn links_planted_where_the_host_writes_are_not_followed() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let victim = f.dir.join("victim");
    fs::write(&victim, "keep\n").unwrap();
    for planted in [ws.path.join(".git"), ws.admin.join("commondir"), ws.admin.join("gitdir")] {
        fs::remove_file(&planted).unwrap();
        std::os::unix::fs::symlink(&victim, &planted).unwrap();
    }
    // The reflog of a card that has no branch yet.
    let log = f.root.join(".git/logs/refs/heads/card/8");
    std::os::unix::fs::symlink(&victim, &log).unwrap();

    repo.prepare(&ws).unwrap();
    repo.prepare(&repo.workspace(8, &f.objects)).unwrap();
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep\n");
    assert_eq!(f.git(&ws.path, &["status", "--porcelain"]), "");
}

#[test]
fn cleanup_deletes_a_branch_turned_into_a_link_to_main_and_not_main() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let main = repo.main_sha().unwrap();
    fs::write(f.root.join(".git/refs/heads/card/7"), "ref: refs/heads/main\n").unwrap();

    repo.cleanup(&ws, true).unwrap();
    assert_eq!(repo.main_sha().unwrap(), main);
    assert_eq!(repo.tip(7).unwrap(), None);
}

#[test]
fn prepare_restores_a_lost_head_and_index_and_keeps_uncommitted_files() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    fs::write(ws.path.join("draft.txt"), "not committed\n").unwrap();
    for lost in ["HEAD", "index", "gitdir", "commondir"] {
        fs::remove_file(ws.admin.join(lost)).unwrap();
    }

    repo.prepare(&ws).unwrap();
    assert_eq!(f.git(&ws.path, &["status", "--porcelain"]), "?? draft.txt");
    assert_eq!(f.git(&ws.path, &["symbolic-ref", "HEAD"]), "refs/heads/card/7");
}

#[test]
fn prepare_names_who_holds_the_branch() {
    let f = Fixture::new();
    let repo = f.open();
    let other = f.dir.join("mine");
    f.git(&f.root, &["worktree", "add", "-q", "-b", "card/7", other.to_str().unwrap()]);

    let error = repo.prepare(&repo.workspace(7, &f.objects)).unwrap_err();
    assert!(
        matches!(&error, GitError::BranchHeld { branch, holder }
            if branch == "card/7" && Path::new(holder) == other),
        "{error}"
    );
}

#[test]
fn prepare_leaves_alone_a_worktree_that_took_the_admin_name() {
    let f = Fixture::new();
    let repo = f.open();
    let merge = repo.detach(&f.dir.join("home/merge/card-7"), &repo.main_sha().unwrap()).unwrap();
    let ws = repo.workspace(7, &f.objects);
    assert_eq!(merge.admin, ws.admin, "the premise: the same folder name");

    assert!(matches!(repo.prepare(&ws), Err(GitError::Command { .. })));
    assert!(merge.admin.join("gitdir").is_file());
    repo.discard(&merge.path).unwrap();
    repo.prepare(&ws).unwrap();
}

#[test]
fn t90_a_number_left_by_a_lost_card_is_put_away_not_taken_over() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let lost = f.agent_commit(&repo, &ws, "lost.txt", "lost\n");

    let kept = repo.set_aside(&ws).unwrap().expect("the lost work is kept");
    assert_eq!(kept, format!("lost/card-7-{}", &lost[..8]));
    assert_eq!(f.git(&f.root, &["rev-parse", &format!("refs/heads/{kept}")]), lost);
    assert_eq!(repo.tip(7).unwrap(), None);
    assert!(!ws.path.exists() && !ws.objects.exists() && f.alternates().is_empty());

    repo.prepare(&ws).unwrap();
    assert_eq!(repo.ahead(7).unwrap(), Some(0));
    assert!(!ws.path.join("lost.txt").exists());
    // Nothing there, nothing to put away.
    let fresh = repo.workspace(9, &f.objects);
    assert_eq!(repo.set_aside(&fresh).unwrap(), None);
}

#[test]
fn a_prune_while_prepare_rewrites_the_links_takes_nothing() {
    let f = Fixture::new();
    let (repo, ws) = f.card();
    let (gitdir, commondir) = (ws.admin.join("gitdir"), ws.admin.join("commondir"));
    // Never made: discarding it only prunes, as the end of another card's review or merge does.
    let elsewhere = f.dir.join("home/merge/merge-8");
    let done = AtomicBool::new(false);

    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                repo.discard(&elsewhere).unwrap();
            }
        });
        let failure = (0..20).find_map(|round| {
            // git prunes an admin folder with no `gitdir`. `prepare` empties what an agent planted at
            // `commondir` before it writes `gitdir` back: a long time, with that many files.
            fs::remove_file(&commondir).ok();
            fs::create_dir_all(&commondir).ok();
            for n in 0..2000 {
                fs::write(commondir.join(n.to_string()), "").ok();
            }
            fs::remove_file(&gitdir).ok();
            repo.prepare(&ws).err().map(|error| format!("round {round}: {error}"))
        });
        done.store(true, Ordering::Relaxed);
        assert_eq!(failure, None);
    });
    assert_eq!(f.git(&ws.path, &["status", "--porcelain"]), "");
}

#[test]
fn a_prune_waits_for_a_worktree_that_is_being_added() {
    let f = Fixture::new();
    let (began, over) = (f.dir.join("began"), f.dir.join("over"));
    // A filter of the user's holds git in the middle of the add. git makes an admin folder before it
    // fills it: a prune let in there takes a card's worktree from under it, once in some hundreds.
    let slow = format!(
        "sh -c 'touch \"{}\"; sleep 1; touch \"{}\"; cat'",
        began.display(),
        over.display()
    );
    f.git(&f.root, &["config", "filter.slow.smudge", &slow]);
    fs::write(f.root.join(".gitattributes"), "slow.txt filter=slow\n").unwrap();
    f.git(&f.root, &["add", ".gitattributes"]);
    f.commit(&f.root, "slow.txt", "slow\n");
    let repo = f.open();
    let main = f.git(&f.root, &["rev-parse", "main"]);
    let elsewhere = f.dir.join("home/merge/merge-8");

    let card = || repo.prepare(&repo.workspace(7, &f.objects));
    let review = || repo.detach(&f.dir.join("home/review/review-7"), &main).map(drop);
    type Add<'a> = &'a (dyn Fn() -> Result<(), GitError> + Sync);
    let adds: [(&str, Add); 2] = [("a card's", &card), ("a review's", &review)];
    for (whose, add) in adds {
        fs::remove_file(&began).ok();
        fs::remove_file(&over).ok();
        std::thread::scope(|scope| {
            let adding = scope.spawn(add);
            while !began.exists() {
                assert!(!adding.is_finished(), "{whose} worktree was made without the filter");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            // Never made: discarding it only prunes, as the end of another card's run does.
            repo.discard(&elsewhere).unwrap();
            assert!(over.exists(), "pruned while {whose} worktree was being added");
            adding.join().unwrap().unwrap();
        });
    }
}
