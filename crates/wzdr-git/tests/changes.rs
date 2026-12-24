//! What a card changes, as a page shows it: hostile names, hostile settings, answers too long.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use wzdr_git::{FileChange, FileState, Hunk, MAX_COMMITS, MAX_FILES, MAX_LINES, Patch, Repo};

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    /// A repository on `main` with one commit, its checkout then moved to `card/1`.
    fn new() -> Fixture {
        // Not `/tmp`: a script written here must be executable.
        let tmp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let root = tmp.path().canonicalize().unwrap().join("repo");
        fs::create_dir_all(&root).unwrap();
        let fixture = Fixture { _tmp: tmp, root };
        fixture.git(&["init", "-q", "-b", "main"]);
        for (key, value) in
            [("user.name", "user"), ("user.email", "u@wzdr.invalid"), ("commit.gpgsign", "false")]
        {
            fixture.git(&["config", key, value]);
        }
        let numbers: String = (1..=40).map(|n| format!("{n}\n")).collect();
        fixture.write("numbers.txt", numbers.as_bytes());
        fixture.write("kept.txt", b"one\ntwo\nthree\n");
        fixture.write("gone.txt", b"bye\n");
        fixture.write("picture", b"a\0b");
        fixture.commit("start");
        fixture.git(&["checkout", "-q", "-b", "card/1"]);
        fixture
    }

    fn git(&self, args: &[&str]) -> String {
        let mut command = Command::new("git");
        for (name, _) in std::env::vars_os() {
            if name.as_encoded_bytes().starts_with(b"GIT_") {
                command.env_remove(name);
            }
        }
        let out = command.args(args).env("LC_ALL", "C").current_dir(&self.root).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
    }

    fn write(&self, file: &str, content: &[u8]) {
        let path = self.root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn commit(&self, subject: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", subject]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn repo(&self) -> Repo {
        Repo::open(&self.root, "main").unwrap()
    }
}

fn file<'a>(files: &'a [FileChange], path: &str) -> &'a FileChange {
    files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("{path} is not in {files:?}"))
}

fn hunks(patch: Patch) -> (Vec<Hunk>, bool) {
    match patch {
        Patch::Lines { hunks, cut } => (hunks, cut),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_branch_is_read_against_where_it_left_the_main_one() {
    let f = Fixture::new();
    f.write("kept.txt", b"one\nTWO\nthree\n");
    f.commit("Say two louder");
    f.write("new.txt", b"hello\n");
    let tip = f.commit("Add a file");
    // The main branch goes on without the card: that is no change of the card's.
    f.git(&["checkout", "-q", "main"]);
    f.write("elsewhere.txt", b"not the card's\n");
    f.commit("Another card");

    let repo = f.repo();
    let (base, head) = repo.branch_range(1).unwrap().unwrap();
    assert_eq!((base.as_str(), &head), (f.git(&["rev-parse", "main~1"]).as_str(), &tip));
    let changes = repo.changes(&base, &head).unwrap();
    let subjects: Vec<_> = changes.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["Say two louder", "Add a file"]);
    assert_eq!((changes.commit_count, changes.commits[1].sha.as_str()), (2, tip.as_str()));
    assert_eq!(changes.commits[0].author, "user");
    let paths: Vec<_> = changes.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["kept.txt", "new.txt"]);
    assert_eq!((changes.file_count, changes.added, changes.removed), (2, 2, 1));

    let (told, cut) = hunks(repo.patch(&base, &head, "kept.txt", None).unwrap());
    assert!(!cut);
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].old_start, told[0].new_start), (1, 1));
    assert_eq!(told[0].lines, [" one", "-two", "+TWO", " three"]);
    assert_eq!(repo.branch_range(2).unwrap(), None);
}

#[test]
fn a_name_a_binary_and_a_deletion_are_said_for_what_they_are() {
    let f = Fixture::new();
    f.git(&["mv", "numbers.txt", "deep\nname.txt"]);
    f.write("<script>alert(1)</script>.js", "é\u{202e}<b>\r\n".as_bytes());
    f.write("empty", b"");
    f.write("picture", b"a\0c");
    fs::remove_file(f.root.join("gone.txt")).unwrap();
    fs::set_permissions(f.root.join("kept.txt"), fs::Permissions::from_mode(0o755)).unwrap();
    let tip = f.commit("<img src=x onerror=alert(1)>");

    let repo = f.repo();
    let base = repo.main_sha().unwrap();
    let changes = repo.changes(&base, &tip).unwrap();
    assert_eq!(changes.commits[0].subject, "<img src=x onerror=alert(1)>");
    assert_eq!(changes.file_count, 6);

    let moved = file(&changes.files, "deep\nname.txt");
    assert_eq!((moved.state, moved.from.as_deref()), (FileState::Renamed, Some("numbers.txt")));
    assert_eq!(moved.lines, Some((0, 0)));
    let moved = repo.patch(&base, &tip, "deep\nname.txt", Some("numbers.txt")).unwrap();
    assert_eq!(moved, Patch::NoLine);

    let gone = file(&changes.files, "gone.txt");
    assert_eq!((gone.state, gone.lines), (FileState::Deleted, Some((0, 1))));
    assert_eq!(hunks(repo.patch(&base, &tip, "gone.txt", None).unwrap()).0[0].lines, ["-bye"]);

    let picture = file(&changes.files, "picture");
    assert_eq!((picture.state, picture.lines), (FileState::Modified, None));
    assert_eq!(repo.patch(&base, &tip, "picture", None).unwrap(), Patch::Binary);

    // Nothing of a text is interpreted or lost: showing it is the page's.
    let script = file(&changes.files, "<script>alert(1)</script>.js");
    assert_eq!((script.state, script.lines), (FileState::Added, Some((1, 0))));
    let (told, _) = hunks(repo.patch(&base, &tip, &script.path, None).unwrap());
    assert_eq!(told[0].lines, ["+é\u{202e}<b>\r"]);

    assert_eq!(repo.patch(&base, &tip, "empty", None).unwrap(), Patch::NoLine);
    assert_eq!(repo.patch(&base, &tip, "kept.txt", None).unwrap(), Patch::NoLine);
    assert_eq!(repo.patch(&base, &tip, "never.txt", None).unwrap(), Patch::Unchanged);
    // A path is a name, never a pattern or an option.
    for odd in ["*", ":(glob)**", "--output=x", "../repo/kept.txt"] {
        assert!(
            matches!(repo.patch(&base, &tip, odd, None), Ok(Patch::Unchanged) | Err(_)),
            "{odd}"
        );
    }
    assert!(!f.root.join("x").exists());
}

#[test]
fn no_program_a_repository_names_is_run_and_no_setting_changes_the_answer() {
    let f = Fixture::new();
    let ran = f.root.join("ran");
    let script = f.root.join(".git/evil.sh");
    fs::write(&script, format!("#!/bin/sh\ntouch {}\necho evil\n", ran.display())).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let script = script.display().to_string();
    for (key, value) in [
        ("diff.external", script.as_str()),
        ("diff.evil.command", &script),
        ("diff.evil.textconv", &script),
        ("diff.noprefix", "true"),
        ("diff.context", "0"),
        ("color.ui", "always"),
        ("color.diff", "always"),
        ("log.showSignature", "true"),
        ("format.pretty", "oneline"),
    ] {
        f.git(&["config", key, value]);
    }
    f.write(".gitattributes", b"*.txt diff=evil\n");
    f.write("kept.txt", b"one\nTWO\nthree\n");
    let tip = f.commit("Name a program");

    let repo = f.repo();
    let base = repo.main_sha().unwrap();
    let changes = repo.changes(&base, &tip).unwrap();
    assert_eq!(changes.commits[0].subject, "Name a program");
    assert_eq!(file(&changes.files, "kept.txt").lines, Some((1, 1)));
    let (told, _) = hunks(repo.patch(&base, &tip, "kept.txt", None).unwrap());
    assert_eq!(told[0].lines, [" one", "-two", "+TWO", " three"]);
    assert!(!ran.exists(), "a program of the repository was run");
}

#[test]
fn a_long_answer_is_cut_and_its_count_is_whole() {
    let f = Fixture::new();
    let lines = u32::try_from(MAX_LINES).unwrap() + 2_000;
    let long: String = (0..lines).map(|n| format!("line {n}\n")).collect();
    f.write("long.txt", long.as_bytes());
    f.write("wide.txt", "é".repeat(5_000).as_bytes());
    let many = MAX_FILES + 20;
    for n in 0..many {
        f.write(&format!("many/{n}"), b"x\n");
    }
    for n in 0..MAX_COMMITS + 2 {
        f.commit(&format!("commit {n}"));
    }
    let repo = f.repo();
    let (base, head) = repo.branch_range(1).unwrap().unwrap();
    let changes = repo.changes(&base, &head).unwrap();
    assert_eq!((changes.commits.len(), changes.commit_count), (MAX_COMMITS, 52));
    assert_eq!(changes.commits.last().unwrap().subject, "commit 51");
    assert_eq!(changes.files.len(), MAX_FILES);
    assert_eq!(changes.file_count as usize, many + 2);
    assert_eq!(changes.added, u64::from(lines) + many as u64 + 1);

    let (told, cut) = hunks(repo.patch(&base, &head, "long.txt", None).unwrap());
    assert!(cut);
    assert_eq!(told.iter().map(|h| h.lines.len()).sum::<usize>(), MAX_LINES);
    let (told, cut) = hunks(repo.patch(&base, &head, "wide.txt", None).unwrap());
    assert!(!cut);
    assert!(told[0].lines[0].chars().count() < 1_010 && told[0].lines[0].ends_with('…'));
}

#[test]
fn a_file_past_the_size_is_told_without_its_lines() {
    let f = Fixture::new();
    f.write("huge.txt", &b"0123456789abcde\n".repeat(600_000));
    let tip = f.commit("Something heavy");
    let repo = f.repo();
    let base = repo.main_sha().unwrap();
    assert_eq!(file(&repo.changes(&base, &tip).unwrap().files, "huge.txt").lines, None);
    assert_eq!(repo.patch(&base, &tip, "huge.txt", None).unwrap(), Patch::Binary);
}

#[test]
fn what_a_forge_landed_starts_where_the_main_branch_was() {
    let f = Fixture::new();
    f.write("a", b"a\n");
    f.commit("One");
    f.write("b", b"b\n");
    let tip = f.commit("Two");
    f.git(&["checkout", "-q", "main"]);
    f.write("c", b"c\n");
    let before = f.commit("Another card");
    let repo = f.repo();

    // A merge commit.
    f.git(&["merge", "-q", "--no-ff", "-m", "Merge", "card/1"]);
    let sha = f.git(&["rev-parse", "HEAD"]);
    assert_eq!(repo.landed_from(&tip, &sha).unwrap(), before);
    assert_eq!(repo.parent(&sha).unwrap(), Some(before.clone()));
    // One commit of all.
    f.git(&["reset", "-q", "--hard", &before]);
    f.git(&["merge", "-q", "--squash", "card/1"]);
    let sha = f.commit("The card (#7)");
    assert_eq!(repo.landed_from(&tip, &sha).unwrap(), before);
    // As many commits as there were.
    f.git(&["reset", "-q", "--hard", &before]);
    f.git(&["cherry-pick", "main..card/1"]);
    let sha = f.git(&["rev-parse", "HEAD"]);
    assert_eq!(repo.landed_from(&tip, &sha).unwrap(), before);
    assert_eq!(repo.changes(&before, &sha).unwrap().file_count, 2);

    assert!(repo.has_commit(&tip).unwrap());
    assert!(!repo.has_commit(&"1".repeat(40)).unwrap());
    let first = f.git(&["rev-list", "--max-parents=0", "main"]);
    assert_eq!(repo.parent(&first).unwrap(), None);
}
