#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The bubblewrap side: the argument list (tests 1, 3, 4 and the refusals), then a real sandbox
//! (tests 5 to 7, Linux) and the detection (test 8).
//!
//! A test that needs the sandbox fails when the machine has none that runs. Under
//! `WZDR_ALLOW_NO_SANDBOX=1` it prints why it is skipped instead — on the real standard error, so
//! that the line shows without `--nocapture`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use wzdr_sandbox::{
    Access, Backend, HIDDEN_FD, Mount, SandboxError, SandboxSpec, Wrapped, backend_name, detect,
    self_test, wrap,
};

/// What stands for the temporary root in the golden file.
const ROOT: &str = "<root>";
/// Set for the child process of test 8.
const CHILD: &str = "WZDR_SANDBOX_TEST_CHILD";

/// A temporary folder under the build folder, its path resolved.
fn temp_root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("sandbox-")
        .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    (dir, root)
}

/// A line on the real standard error: the test harness captures `eprintln!`, not this.
fn say(line: &str) {
    std::io::stderr().write_all(format!("{line}\n").as_bytes()).unwrap();
}

fn bwrap() -> Backend {
    Backend::Bubblewrap { program: PathBuf::from("/usr/bin/bwrap"), version: "0.11.0".to_owned() }
}

fn mount(host: impl Into<PathBuf>, access: Access) -> Mount {
    let host = host.into();
    Mount { guest: host.clone(), host, access }
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

// fixed-spec:begin — `tests/bwrap.rs` and `tests/seatbelt.rs` hold the same lines; the second compares them.
/// The specification of a work run, as the engine builds it, on folders made under `root`.
fn work_spec(root: &Path) -> SandboxSpec {
    let at = |rest: &str| root.join(rest);
    for folder in [
        "repo/.worktrees/card-7",
        "repo/.git/worktrees/card-7",
        "repo/.git/refs/heads/card",
        "repo/.git/logs/refs/heads/card",
        "state/objects/card-7",
        "state/runs/3/context",
        "state/runs/3/tmp",
    ] {
        std::fs::create_dir_all(at(folder)).unwrap();
    }
    std::fs::write(at("repo/.env"), "KEY=value\n").unwrap();
    SandboxSpec {
        mounts: vec![
            mount("/usr", Access::ReadOnly),
            mount("/etc", Access::ReadOnly),
            mount(at("repo"), Access::ReadOnly),
            mount(at("repo/.worktrees/card-7"), Access::ReadWrite),
            mount(at("state/objects/card-7"), Access::ReadWrite),
            mount(at("repo/.git/worktrees/card-7"), Access::ReadWrite),
            mount(at("repo/.git/refs/heads/card"), Access::ReadWrite),
            mount(at("repo/.git/logs/refs/heads/card"), Access::ReadWrite),
            mount(at("state/runs/3/context"), Access::ReadOnly),
        ],
        masks: vec![at("repo/.env")],
        tmp: at("state/runs/3/tmp"),
        home: PathBuf::from("/home/agent"),
        env: pairs(&[
            ("PATH", "/usr/bin:/bin"),
            ("HOME", "/home/agent"),
            ("LANG", "C.UTF-8"),
            ("WZDR_CARD", "7"),
        ]),
        network: true,
        chdir: at("repo/.worktrees/card-7"),
    }
}
// fixed-spec:end

fn work_wrapped(spec: &SandboxSpec, root: &Path) -> Result<Wrapped, SandboxError> {
    let program_args = ["--session".to_owned(), "one two".to_owned()];
    let wrapped = wrap(
        &bwrap(),
        spec,
        Path::new("/opt/harness/agent"),
        &program_args,
        &root.join("scratch"),
    )?;
    assert_eq!(wrapped.program, Path::new("/usr/bin/bwrap"));
    // the one file bubblewrap needs: the empty file of the masks, when there is a mask
    let empty = (root.join("scratch/empty"), String::new());
    assert_eq!(wrapped.files, if spec.masks.is_empty() { vec![] } else { vec![empty] });
    Ok(wrapped)
}

/// The command line: what every user of the host reads.
fn work_args(spec: &SandboxSpec, root: &Path) -> Result<Vec<String>, SandboxError> {
    work_wrapped(spec, root).map(|wrapped| wrapped.args)
}

fn spec_refusal(spec: &SandboxSpec, root: &Path) -> String {
    match work_args(spec, root) {
        Err(SandboxError::Spec(sentence)) => sentence,
        other => panic!("expected a refusal of the specification, got {other:?}"),
    }
}

#[test]
fn t1_golden_bubblewrap_arguments() {
    let (_dir, root) = temp_root();
    let spec = work_spec(&root);
    let args = work_args(&spec, &root).unwrap();
    assert_eq!(args, work_args(&spec, &root).unwrap(), "the same input, another output");

    let got: Vec<String> =
        args.iter().map(|arg| arg.replace(root.to_str().unwrap(), ROOT)).collect();
    let golden = include_str!("golden/bwrap-work.txt");
    let want: Vec<&str> = golden.lines().collect();
    assert_eq!(got, want, "one argument a line, got:\n{}", got.join("\n"));
}

#[test]
fn the_environment_is_read_from_a_descriptor_not_from_the_command_line() {
    const SECRET: &str = "0123456789abcdef-not-on-a-command-line";
    let (_dir, root) = temp_root();
    let mut spec = work_spec(&root);
    spec.env.push(("WZDR_TOKEN".to_owned(), SECRET.to_owned()));
    let wrapped = work_wrapped(&spec, &root).unwrap();

    // every variable is an argument bubblewrap reads from the descriptor, in the order given…
    let want: Vec<String> = spec
        .env
        .iter()
        .flat_map(|(name, value)| ["--setenv".to_owned(), name.clone(), value.clone()])
        .collect();
    assert_eq!(wrapped.hidden, want);
    assert_eq!(wrapped.hidden[wrapped.hidden.len() - 3..], ["--setenv", "WZDR_TOKEN", SECRET]);
    // …named once, after the environment was cleared: set before, a variable would be cleared too
    let args = &wrapped.args;
    let at = |wanted: &str| args.iter().position(|arg| arg == wanted);
    let slot = at(HIDDEN_FD).expect("a place for the descriptor's number");
    assert_eq!(args[slot - 1], "--args");
    assert_eq!(at("--clearenv"), Some(slot - 2), "{args:?}");
    assert_eq!(args.iter().filter(|arg| *arg == "--args" || *arg == HIDDEN_FD).count(), 2);
    // …and none is on the command line, where bubblewrap's own environment holds nothing
    let shown: Vec<&String> =
        args.iter().filter(|arg| arg.contains(SECRET) || *arg == "--setenv").collect();
    assert!(shown.is_empty(), "{shown:?}");
    assert_eq!(wrapped.env, []);

    // arguments to hand over and no place for the descriptor's number: no command
    let mut nowhere = wrapped.clone();
    nowhere.args.retain(|arg| arg != HIDDEN_FD);
    let refused = nowhere.command().map(|_| ()).unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::InvalidInput, "{refused}");

    // no variable: no descriptor to read, the environment is cleared all the same
    spec.env.clear();
    let wrapped = work_wrapped(&spec, &root).unwrap();
    assert_eq!(wrapped.hidden, [""; 0]);
    assert!(!wrapped.args.iter().any(|arg| arg == "--args" || arg == HIDDEN_FD));
    assert!(wrapped.args.contains(&"--clearenv".to_owned()));
}

#[test]
fn a_masked_file_is_the_empty_file_of_the_scratch_folder() {
    let (_dir, root) = temp_root();
    let mut spec = work_spec(&root);
    let empty = root.join("scratch/empty").to_str().unwrap().to_owned();
    assert!(work_args(&spec, &root).unwrap().contains(&empty));

    // no mask: no file to write, and nothing of the scratch folder in the command
    spec.masks.clear();
    assert!(!work_args(&spec, &root).unwrap().contains(&empty));

    // the folder of that file is checked like every other path
    let relative = wrap(&bwrap(), &work_spec(&root), Path::new("true"), &[], Path::new("scratch"));
    match relative {
        Err(SandboxError::Spec(sentence)) => assert!(sentence.contains("must be absolute")),
        other => panic!("expected a refusal of the specification, got {other:?}"),
    }
}

#[test]
fn t3_no_network_shares_none() {
    let (_dir, root) = temp_root();
    let mut spec = work_spec(&root);
    let shared = "--share-net".to_owned();
    assert!(work_args(&spec, &root).unwrap().contains(&shared));

    spec.network = false;
    let args = work_args(&spec, &root).unwrap();
    assert!(!args.contains(&shared), "{args:?}");
    assert_eq!(args[0], "--unshare-all");
}

#[test]
fn t4_relative_mount_path_is_refused() {
    let (_dir, root) = temp_root();
    let mut spec = work_spec(&root);
    spec.mounts[2].host = PathBuf::from("repo");
    assert!(spec_refusal(&spec, &root).contains("a mount's host path must be absolute"));

    let mut spec = work_spec(&root);
    spec.mounts[2].guest = PathBuf::from("repo");
    assert!(spec_refusal(&spec, &root).contains("a mount's guest path must be absolute"));
}

#[test]
fn every_other_path_must_be_absolute_and_plain() {
    let (_dir, root) = temp_root();
    let relative = PathBuf::from("somewhere");
    type Set = fn(&mut SandboxSpec, PathBuf);
    let cases: [(&str, Set); 4] = [
        ("a masked file", |spec, path| spec.masks[0] = path),
        ("the temporary folder", |spec, path| spec.tmp = path),
        ("the home", |spec, path| spec.home = path),
        ("the working directory", |spec, path| spec.chdir = path),
    ];
    for (what, set) in cases {
        let mut spec = work_spec(&root);
        set(&mut spec, relative.clone());
        let sentence = spec_refusal(&spec, &root);
        let expected = format!("{what} must be absolute and without `..`: somewhere");
        assert_eq!(sentence, expected);
    }

    let mut spec = work_spec(&root);
    spec.mounts[2].guest = root.join("repo/../elsewhere");
    assert!(spec_refusal(&spec, &root).contains("without `..`"));

    #[cfg(unix)]
    for bytes in [&b"/not/\xff/text"[..], &b"/a/nul\0/inside"[..]] {
        use std::os::unix::ffi::OsStrExt as _;
        let mut spec = work_spec(&root);
        spec.chdir = PathBuf::from(std::ffi::OsStr::from_bytes(bytes));
        assert!(spec_refusal(&spec, &root).contains("a path is not text"), "{bytes:?}");
    }
}

#[test]
fn a_host_path_that_does_not_exist_is_refused() {
    let (_dir, root) = temp_root();
    let mut spec = work_spec(&root);
    spec.mounts[2].host = root.join("nothing-here");
    let sentence = spec_refusal(&spec, &root);
    assert!(sentence.contains("does not exist") && sentence.contains("nothing-here"), "{sentence}");

    let mut spec = work_spec(&root);
    spec.tmp = root.join("repo/.env");
    assert!(spec_refusal(&spec, &root).contains("the temporary folder is not a folder"));
}

#[test]
fn a_mount_that_would_cover_an_earlier_one_is_refused() {
    let (_dir, root) = temp_root();
    let card = "repo/.worktrees/card-7";
    std::fs::create_dir_all(root.join(card).join("vendor")).unwrap();

    // read-only inside read-write: the read-write parent, applied after it, would undo it
    let mut spec = work_spec(&root);
    spec.mounts.push(mount(root.join(card).join("vendor"), Access::ReadOnly));
    let sentence = spec_refusal(&spec, &root);
    assert!(sentence.contains("would cover") && sentence.contains("vendor"), "{sentence}");
    // the same folder read-write is a child after its parent: accepted
    spec.mounts.last_mut().unwrap().access = Access::ReadWrite;
    work_args(&spec, &root).unwrap();

    // a parent listed after its child
    let mut spec = work_spec(&root);
    spec.mounts.insert(2, mount(root.join("repo/.git"), Access::ReadOnly));
    assert!(spec_refusal(&spec, &root).contains("would cover"));

    // the same guest path twice
    let mut spec = work_spec(&root);
    spec.mounts.push(mount(root.join("repo"), Access::ReadOnly));
    assert!(spec_refusal(&spec, &root).contains("would cover"));

    // over what the sandbox itself puts in place: the home, /tmp, /proc, /dev
    for guest in ["/home", "/home/agent", "/tmp", "/proc", "/dev", "/"] {
        let mut spec = work_spec(&root);
        spec.mounts.push(Mount {
            host: root.join("repo"),
            guest: PathBuf::from(guest),
            access: Access::ReadOnly,
        });
        assert!(spec_refusal(&spec, &root).contains("would cover"), "a mount at {guest}");
    }
}

#[test]
fn a_name_that_is_no_variable_is_refused() {
    let (_dir, root) = temp_root();
    for (name, value) in [("", "x"), ("A=B", "x"), ("A\0", "x"), ("A", "x\0")] {
        let mut spec = work_spec(&root);
        spec.env.push((name.to_owned(), value.to_owned()));
        assert!(
            spec_refusal(&spec, &root).contains("not an environment variable"),
            "{name:?}={value:?}"
        );
    }
}

#[test]
fn a_path_already_visible_is_a_link() {
    let (_dir, root) = temp_root();
    let alias = Mount {
        host: PathBuf::from("/usr/bin"),
        guest: PathBuf::from("/bin"),
        access: Access::ReadOnly,
    };
    let triple = |option: &str| [option.to_owned(), "/usr/bin".to_owned(), "/bin".to_owned()];
    let holds =
        |args: &[String], option: &str| args.windows(3).any(|three| three == triple(option));

    // `/usr` shows at its own path: `/usr/bin` is already there, `/bin` links to it
    let mut spec = work_spec(&root);
    spec.mounts.insert(1, alias.clone());
    let args = work_args(&spec, &root).unwrap();
    assert!(holds(&args, "--symlink") && !holds(&args, "--ro-bind"), "{args:?}");

    // nothing shows `/usr/bin` before it: a bind
    let mut spec = work_spec(&root);
    spec.mounts[0] = alias.clone();
    let args = work_args(&spec, &root).unwrap();
    assert!(holds(&args, "--ro-bind") && !holds(&args, "--symlink"), "{args:?}");

    // `/usr` shows something else than the host's: a bind
    let mut spec = work_spec(&root);
    spec.mounts[0].host = root.join("repo");
    spec.mounts.insert(1, alias.clone());
    let args = work_args(&spec, &root).unwrap();
    assert!(holds(&args, "--ro-bind") && !holds(&args, "--symlink"), "{args:?}");

    // `/usr` shows at its own path, but something else was put over `/usr/bin` since: a bind
    let mut spec = work_spec(&root);
    let over = Mount {
        host: root.join("repo"),
        guest: PathBuf::from("/usr/bin"),
        access: Access::ReadOnly,
    };
    spec.mounts.splice(1..1, [over, alias.clone()]);
    let args = work_args(&spec, &root).unwrap();
    assert!(holds(&args, "--ro-bind") && !holds(&args, "--symlink"), "{args:?}");

    // a folder inside one that shows at its own path, itself at its own path: a bind, not a link
    // to itself
    let mut spec = work_spec(&root);
    spec.mounts.insert(1, mount("/usr/bin", Access::ReadOnly));
    let args = work_args(&spec, &root).unwrap();
    let inner = ["--ro-bind".to_owned(), "/usr/bin".to_owned(), "/usr/bin".to_owned()];
    assert!(args.windows(3).any(|three| three == inner), "{args:?}");
    assert!(!args.contains(&"--symlink".to_owned()), "{args:?}");

    // read-write is never a link
    let mut spec = work_spec(&root);
    spec.mounts.insert(1, Mount { access: Access::ReadWrite, ..alias });
    let args = work_args(&spec, &root).unwrap();
    let bound = ["--bind".to_owned(), "/usr/bin".to_owned(), "/bin".to_owned()];
    assert!(args.windows(3).any(|three| three == bound) && !holds(&args, "--symlink"), "{args:?}");
}

#[test]
fn no_backend_wraps_nothing() {
    let (_dir, root) = temp_root();
    let none = Backend::Unavailable { detail: "nothing here".to_owned() };
    let wrapped = wrap(&none, &work_spec(&root), Path::new("true"), &[], &root);
    assert_eq!(wrapped, Err(SandboxError::Unavailable("nothing here".to_owned())));
    assert_eq!(self_test(&none), Err(SandboxError::Unavailable("nothing here".to_owned())));
    assert_eq!(backend_name(&none), "none");
    assert_eq!(backend_name(&bwrap()), "bubblewrap");
}

/// Not a test of its own: what [`detect_in_a_child`] runs.
#[test]
fn helper_detect() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let backend = detect();
    let detail = match &backend {
        Backend::Unavailable { detail } => detail.clone(),
        _ => String::new(),
    };
    say(&format!("backend={}\ndetail={detail}", backend_name(&backend)));
}

/// What `detect` finds with this `PATH`, from this folder. `detect` reads the process's `PATH`:
/// a process of its own, so that no other test sees the change.
fn detect_in_a_child(path: &str, folder: &Path) -> (String, String) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "helper_detect", "--nocapture"])
        .env("PATH", path)
        .env(CHILD, "1")
        .current_dir(folder)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let line = |key: &str| {
        let found = stderr.lines().find_map(|line| line.strip_prefix(key));
        found.unwrap_or_else(|| panic!("{stderr}")).to_owned()
    };
    (line("backend="), line("detail="))
}

/// A program of the host, by its name: the tests borrow `true` and `false`.
#[cfg(unix)]
fn host_program(name: &str) -> PathBuf {
    let found =
        ["/usr/bin", "/bin"].iter().map(|dir| Path::new(dir).join(name)).find(|p| p.is_file());
    found.unwrap_or_else(|| panic!("no `{name}` on this host"))
}

#[cfg(unix)]
#[test]
fn t8_empty_path_detects_nothing_and_names_the_program() {
    // A sandbox program in the current folder is never taken, whatever `PATH` says of it.
    let (_dir, root) = temp_root();
    for name in ["bwrap", "sandbox-exec"] {
        std::os::unix::fs::symlink(host_program("true"), root.join(name)).unwrap();
    }
    let program = if cfg!(target_os = "macos") { "sandbox-exec" } else { "Install bubblewrap" };
    for path in ["", ".", ":"] {
        let (backend, detail) = detect_in_a_child(path, &root);
        assert_eq!(backend, "none", "PATH={path:?}: {detail}");
        assert!(detail.contains(program), "PATH={path:?}: {detail}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_program_that_does_not_answer_is_not_a_sandbox() {
    let (_dir, root) = temp_root();
    std::os::unix::fs::symlink(host_program("false"), root.join("bwrap")).unwrap();
    let (backend, detail) = detect_in_a_child(root.to_str().unwrap(), &root);
    assert_eq!(backend, "none");
    assert!(detail.contains("does not answer `--version`"), "{detail}");
}

#[cfg(unix)]
#[test]
fn a_program_that_starts_no_sandbox_fails_the_self_test() {
    let unavailable = |program: PathBuf| match self_test(&Backend::Bubblewrap {
        program,
        version: String::new(),
    }) {
        Err(SandboxError::Unavailable(sentence)) => sentence,
        other => panic!("expected no sandbox, got {other:?}"),
    };
    let sentence = unavailable(host_program("false"));
    assert!(
        sentence.contains("cannot start a sandbox") && sentence.contains("namespaces"),
        "{sentence}"
    );
    assert!(unavailable(PathBuf::from("/nowhere/bwrap")).contains("does not start"));
}

#[cfg(target_os = "linux")]
mod live {
    use std::collections::BTreeMap;
    use std::io::{BufRead as _, BufReader, Read as _};
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::time::Duration;

    use wzdr_sandbox::system_mounts;

    use super::*;

    /// The machine's sandbox, proven to run. Without one: a failure — or, under
    /// `WZDR_ALLOW_NO_SANDBOX=1`, `None` after a line that says why.
    fn sandbox() -> Option<Backend> {
        let backend = detect();
        let problem = match &backend {
            // the sentence opens on « no sandbox program »
            Backend::Unavailable { detail } => Some(detail.clone()),
            found => self_test(found)
                .err()
                .map(|error| format!("the sandbox program does not run here ({error})")),
        };
        let Some(problem) = problem else { return Some(backend) };
        if std::env::var("WZDR_ALLOW_NO_SANDBOX").as_deref() == Ok("1") {
            say(&format!("skipped: {problem}"));
            return None;
        }
        panic!("{problem} — WZDR_ALLOW_NO_SANDBOX=1 skips the tests that need one");
    }

    /// The host's system, a read-only folder with a read-write one inside, a folder left out.
    fn live_spec(root: &Path) -> SandboxSpec {
        for folder in ["seen/open", "hidden", "tmp"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("seen/.env"), "KEY=value\n").unwrap();
        std::fs::write(root.join("hidden/secret"), "secret\n").unwrap();
        let mut mounts = system_mounts();
        mounts.push(mount(root.join("seen"), Access::ReadOnly));
        mounts.push(mount(root.join("seen/open"), Access::ReadWrite));
        SandboxSpec {
            mounts,
            masks: vec![root.join("seen/.env")],
            tmp: root.join("tmp"),
            home: PathBuf::from("/home/agent"),
            env: pairs(&[("PATH", "/usr/bin:/bin"), ("HOME", "/home/agent"), ("WZDR_CARD", "7")]),
            network: true,
            chdir: root.join("seen/open"),
        }
    }

    /// Wraps, and writes the files the command needs — in a folder the sandbox does not see.
    fn ready(backend: &Backend, spec: &SandboxSpec, program: &str, args: &[&str]) -> Wrapped {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        let scratch = spec.tmp.with_file_name("scratch");
        let wrapped = wrap(backend, spec, Path::new(program), &args, &scratch).unwrap();
        for (path, content) in &wrapped.files {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        wrapped
    }

    fn run(backend: &Backend, spec: &SandboxSpec, program: &str, args: &[&str]) -> String {
        let mut command = ready(backend, spec, program, args).command().unwrap();
        printed(&mut command)
    }

    /// What a command that succeeds prints.
    fn printed(command: &mut Command) -> String {
        let output = command.stdin(Stdio::null()).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "in the sandbox: {} {stderr}", output.status);
        String::from_utf8(output.stdout).unwrap()
    }

    fn names(folder: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(folder).unwrap();
        entries.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn t5_self_test_passes() {
        let Some(backend) = sandbox() else { return };
        assert_eq!(self_test(&backend), Ok(()));
        assert_eq!(backend_name(&backend), "bubblewrap");
    }

    #[test]
    fn t6_a_wrapped_program_sees_what_the_specification_says() {
        let Some(backend) = sandbox() else { return };
        let (_dir, root) = temp_root();
        let spec = live_spec(&root);
        let seen = root.join("seen");
        let open = seen.join("open");
        let user_home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_dir());

        let script = r#"
            echo @home; ls -A "$1" 2>/dev/null
            echo @agent; ls -A /home/agent
            echo @root; ls -A "$4"
            echo @write
            (echo x > "$2/new") 2>/dev/null && echo read-only:written || echo read-only:refused
            (echo x > "$3/new") 2>/dev/null && echo read-write:written || echo read-write:refused
            (echo x > /tmp/new) 2>/dev/null && echo tmp:written || echo tmp:refused
            echo @mask
            if content=$(cat "$2/.env" 2>/dev/null); then echo "read:[$content]"; else echo unreadable; fi
            (echo x > "$2/.env") 2>/dev/null && echo mask:written || echo mask:refused
            echo @pids; for p in /proc/[0-9]*; do echo "${p#/proc/}"; done
            echo @resolver; cat /etc/resolv.conf > /dev/null 2>&1 && echo readable || echo unreadable
        "#;
        let user_home_text =
            user_home.as_ref().map_or("/nonexistent", |home| home.to_str().unwrap());
        let out = run(
            &backend,
            &spec,
            "sh",
            &[
                "-c",
                script,
                "sh",
                user_home_text,
                seen.to_str().unwrap(),
                open.to_str().unwrap(),
                root.to_str().unwrap(),
            ],
        );
        let mut sections: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut current = "";
        for line in out.lines() {
            match line.strip_prefix('@') {
                Some(name) => current = name,
                None => sections.entry(current).or_default().push(line),
            }
            sections.entry(current).or_default();
        }
        let section = |name: &str| sections.get(name).unwrap_or_else(|| panic!("{out}")).clone();

        // The user's home: nothing of it but the one branch that leads to a mounted folder.
        if let Some(home) = &user_home {
            let branch = root.strip_prefix(home).ok().and_then(|rest| rest.components().next());
            let branch = branch.map(|part| part.as_os_str().to_string_lossy().into_owned());
            let inside = section("home");
            let leaked: Vec<&&str> =
                inside.iter().filter(|name| Some(**name) != branch.as_deref()).collect();
            assert!(leaked.is_empty(), "the user's home shows {leaked:?}");
            let hidden = names(home).iter().filter(|name| Some(*name) != branch.as_ref()).count();
            if hidden == 0 {
                say("note: the home of this run holds nothing to hide");
            }
        }
        // A folder beside a mounted one is not there: its parent appears, with that one branch.
        assert!(names(&root).contains(&"hidden".to_owned()));
        assert_eq!(section("root"), ["seen"]);
        assert_eq!(section("agent"), [""; 0], "the sandbox's home is empty");

        assert_eq!(section("write"), ["read-only:refused", "read-write:written", "tmp:written"]);
        assert!(!seen.join("new").exists());
        assert_eq!(std::fs::read_to_string(open.join("new")).unwrap(), "x\n");
        assert_eq!(std::fs::read_to_string(root.join("tmp/new")).unwrap(), "x\n");

        assert_eq!(std::fs::read_to_string(seen.join(".env")).unwrap(), "KEY=value\n");
        assert_eq!(section("mask"), ["read:[]", "mask:refused"], "a masked file reads empty");

        // Its own processes only: a namespace that starts at 1, and far fewer than the host's.
        let pids: Vec<u32> = section("pids").iter().map(|pid| pid.parse().unwrap()).collect();
        let host =
            names(Path::new("/proc")).iter().filter(|name| name.parse::<u32>().is_ok()).count();
        assert!(pids.contains(&1) && pids.iter().all(|pid| *pid < 10), "{pids:?}");
        assert!(pids.len() < host, "{} processes inside, {host} on the host", pids.len());

        // Offline, so no name is asked of a server: the resolver's file is there to be read.
        if std::fs::read("/etc/resolv.conf").is_ok() {
            assert_eq!(section("resolver"), ["readable"]);
        }

        // The environment: the specification's variables, and the PWD bubblewrap sets itself —
        // none of the test's own, an empty value and a value of several lines as they are. A
        // command spawned a second time gives them again: the descriptor is read from its start.
        let mut spec = spec;
        spec.env.push(("EMPTY".to_owned(), String::new()));
        spec.env.push(("LINES".to_owned(), "one\ntwo".to_owned()));
        let mut expected: Vec<String> =
            spec.env.iter().map(|(name, value)| format!("{name}={value}")).collect();
        expected.push(format!("PWD={}", open.display()));
        expected.sort();
        let mut command = ready(&backend, &spec, "env", &["-0"]).command().unwrap();
        for spawn in ["first", "second"] {
            let out = printed(&mut command);
            let mut variables: Vec<&str> = out.split_terminator('\0').collect();
            variables.sort();
            assert_eq!(variables, expected, "the {spawn} spawn");
        }
    }

    /// The command line of `pid` and of every process below it, as the host shows them to any
    /// of its users: `/proc/<pid>/cmdline` is readable by all, `/proc/<pid>/environ` by its owner.
    fn command_lines(pid: u32) -> Vec<String> {
        let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for name in names(Path::new("/proc")) {
            let Ok(process) = name.parse::<u32>() else { continue };
            // gone since it was listed: not one of ours any more
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{process}/stat")) else {
                continue;
            };
            // `<pid> (<name>) <state> <parent> …`, and a name may hold spaces and brackets
            let after_name = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
            if let Some(Ok(parent)) = after_name.split_whitespace().nth(1).map(str::parse) {
                children.entry(parent).or_default().push(process);
            }
        }
        let mut lines = Vec::new();
        let mut todo = vec![pid];
        while let Some(process) = todo.pop() {
            if let Ok(bytes) = std::fs::read(format!("/proc/{process}/cmdline")) {
                lines.push(String::from_utf8_lossy(&bytes).replace('\0', " "));
            }
            todo.extend(children.get(&process).into_iter().flatten());
        }
        lines
    }

    #[test]
    fn no_value_of_the_environment_shows_on_a_command_line() {
        const SECRET: &str = "0123456789abcdef-not-on-a-command-line";
        let Some(backend) = sandbox() else { return };
        let (_dir, root) = temp_root();
        let mut spec = live_spec(&root);
        spec.env.push(("WZDR_TOKEN".to_owned(), SECRET.to_owned()));
        let script = r#"echo "token=$WZDR_TOKEN"; sleep 30"#;
        let wrapped = ready(&backend, &spec, "sh", &["-c", script]);

        let mut command = wrapped.command().unwrap();
        let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (line_tx, line_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(stdout).read_line(&mut line).unwrap();
            line_tx.send(line).unwrap();
        });
        let printed = line_rx.recv_timeout(Duration::from_secs(20));
        // the shell has printed and waits on its `sleep`: the whole tree is there to be read
        let lines = command_lines(child.id());
        child.kill().unwrap();
        child.wait().unwrap();

        // The premise: the program has the value, and the host's view of its tree was read —
        // bubblewrap, the bubblewrap that stays as the sandbox's first process, the program.
        assert_eq!(printed.expect("the sandbox started").trim(), format!("token={SECRET}"));
        assert!(lines.len() >= 3, "{lines:#?}");
        assert!(lines[0].contains("--clearenv") && lines.iter().any(|l| l.contains("sleep 30")));
        // the descriptor is named by its number, which is none of the three standard ones
        let named = lines[0].split(' ').skip_while(|arg| *arg != "--args").nth(1);
        assert!(named.is_some_and(|fd| fd.parse::<u32>().is_ok_and(|fd| fd > 2)), "{}", lines[0]);

        let shown: Vec<&String> = lines.iter().filter(|line| line.contains(SECRET)).collect();
        assert!(shown.is_empty(), "any user of the host reads the value in: {shown:#?}");

        // Spawned by hand — the program and its arguments, as before — nothing starts: no
        // sandbox with an environment that would be empty, or the launcher's own.
        let by_hand =
            Command::new(&wrapped.program).args(&wrapped.args).stdin(Stdio::null()).output();
        let by_hand = by_hand.unwrap();
        assert!(!by_hand.status.success() && by_hand.stdout.is_empty(), "{by_hand:?}");
        assert!(String::from_utf8_lossy(&by_hand.stderr).contains(HIDDEN_FD), "{by_hand:?}");
    }

    #[test]
    fn the_descriptor_is_open_in_no_other_program() {
        let (_dir, root) = temp_root();
        let wrapped =
            wrap(&bwrap(), &work_spec(&root), Path::new("true"), &[], &root.join("scratch"));
        // The command holds the descriptor from here on; a second run's sandbox, a `git`, any
        // program started meanwhile must not find the first run's variables open in its hands.
        let command = wrapped.unwrap().command().unwrap();
        let named = command.get_args().skip_while(|arg| *arg != "--args").nth(1).unwrap();
        let ours = std::fs::read_link(format!("/proc/self/fd/{}", named.to_str().unwrap()));
        let ours = ours.unwrap().to_string_lossy().into_owned();
        assert!(ours.contains("memfd:wzdr-sandbox"), "a file in memory, got {ours}");

        let other = Command::new("ls").args(["-l", "/proc/self/fd"]).output().unwrap();
        let listed = String::from_utf8_lossy(&other.stdout);
        assert!(other.status.success() && listed.contains(" 0 -> "), "{other:?}");
        assert!(!listed.contains("memfd:wzdr-sandbox"), "another program inherited it:\n{listed}");
        drop(command);
    }

    #[test]
    fn t7_killing_the_parent_kills_the_tree() {
        let Some(backend) = sandbox() else { return };
        let (_dir, root) = temp_root();
        // No variable: a descriptor made for the test's own child would not pass through the
        // shell that stands between them. The shells find `sleep` on their default path.
        let mut spec = live_spec(&root);
        spec.env.clear();
        let wrapped = ready(&backend, &spec, "sh", &["-c", "sleep 30 & echo started; wait"]);
        assert_eq!(wrapped.hidden, [""; 0]);

        // The sandbox's parent is a shell that starts it and waits — killing the test itself
        // would prove nothing. Every process of the tree holds the pipe: its end is their death.
        let mut parent = Command::new("sh")
            .args(["-c", r#""$@" & wait"#, "sh"])
            .arg(&wrapped.program)
            .args(&wrapped.args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = parent.stdout.take().unwrap();
        let (line_tx, line_rx) = mpsc::channel();
        let (end_tx, end_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            line_tx.send(line).unwrap();
            let mut rest = String::new();
            reader.read_to_string(&mut rest).unwrap();
            end_tx.send(()).unwrap();
        });

        let started = line_rx.recv_timeout(Duration::from_secs(20)).expect("the sandbox started");
        assert_eq!(started.trim(), "started");
        assert!(
            end_rx.recv_timeout(Duration::from_millis(300)).is_err(),
            "the tree ended before its parent was killed"
        );

        parent.kill().unwrap();
        parent.wait().unwrap();
        end_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the sleep outlived the sandbox's parent");
    }
}
