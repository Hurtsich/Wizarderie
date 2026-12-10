#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The seatbelt side: the profile and its command line, as text (tests 2 and 3, and the
//! refusals). Nothing here runs `sandbox-exec`: no Mac ran this profile.

use std::path::{Path, PathBuf};

use wzdr_sandbox::{
    Access, Backend, Mount, SandboxError, SandboxSpec, Wrapped, backend_name, wrap,
};

/// What stands for the temporary root in the golden file.
const ROOT: &str = "<root>";

/// A temporary folder under the build folder, its path resolved.
fn temp_root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("sandbox-")
        .tempdir_in(env!("CARGO_TARGET_TMPDIR"))
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    (dir, root)
}

fn seatbelt() -> Backend {
    Backend::Seatbelt { program: PathBuf::from("/usr/bin/sandbox-exec") }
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
    wrap(&seatbelt(), spec, Path::new("/opt/harness/agent"), &program_args, &root.join("scratch"))
}

/// The profile of the work run, the temporary root replaced by its placeholder.
fn work_profile(spec: &SandboxSpec, root: &Path) -> String {
    let wrapped = work_wrapped(spec, root).unwrap();
    assert_eq!(wrapped.files.len(), 1);
    assert_eq!(wrapped.files[0].0, root.join("scratch/sandbox.sb"));
    wrapped.files[0].1.replace(root.to_str().unwrap(), ROOT)
}

#[test]
fn the_two_test_files_describe_the_same_work_run() {
    let lines = |source: &'static str| {
        let from = source.find("// fixed-spec:begin").unwrap();
        let to = source.find("// fixed-spec:end").unwrap();
        assert!(to - from > 500, "the markers hold the specification");
        &source[from..to]
    };
    assert_eq!(lines(include_str!("bwrap.rs")), lines(include_str!("seatbelt.rs")));
}

#[test]
fn t2_golden_seatbelt_profile() {
    let (_dir, root) = temp_root();
    let spec = work_spec(&root);
    let profile = work_profile(&spec, &root);
    assert_eq!(profile, work_profile(&spec, &root), "the same input, another output");
    assert_eq!(profile, include_str!("golden/seatbelt-work.sb"), "got:\n{profile}");

    assert!(profile.lines().any(|line| line == "(deny default)"));
    let rule = |path: &Path| {
        let quoted =
            format!("\"{}\"", path.to_str().unwrap().replace(root.to_str().unwrap(), ROOT));
        let about: Vec<&str> = profile.lines().filter(|line| line.contains(&quoted)).collect();
        assert!(!about.is_empty(), "no rule names {quoted}");
        about.iter().any(|line| line.contains("(allow") && line.contains("file-write*"))
    };
    for mount in &spec.mounts {
        let writable = mount.access == Access::ReadWrite;
        assert_eq!(rule(&mount.host), writable, "{}", mount.host.display());
    }
    assert!(rule(&spec.tmp) && rule(&spec.home));
    assert!(!rule(&spec.masks[0]), "a masked file is denied, never allowed");

    // The command: the profile's file, the working directory, the program — and no variable: a
    // command line is read by the whole host.
    let wrapped = work_wrapped(&spec, &root).unwrap();
    assert_eq!(wrapped.program, Path::new("/usr/bin/sandbox-exec"));
    let got: Vec<String> =
        wrapped.args.iter().map(|arg| arg.replace(root.to_str().unwrap(), ROOT)).collect();
    let want = [
        "-f",
        "<root>/scratch/sandbox.sb",
        "/bin/sh",
        "-c",
        r#"cd "$0" && exec "$@""#,
        "<root>/repo/.worktrees/card-7",
        "/opt/harness/agent",
        "--session",
        "one two",
    ];
    assert_eq!(got, want);

    // The variables are the environment `sandbox-exec` is started with, and all of it: the
    // specification's, then the temporary folder's name.
    let mut env = spec.env.clone();
    env.push(("TMPDIR".to_owned(), root.join("state/runs/3/tmp").to_str().unwrap().to_owned()));
    assert_eq!(wrapped.env, env);
    assert_eq!(wrapped.hidden, [""; 0]);
    let command = wrapped.command().unwrap();
    let text = |part: &std::ffi::OsStr| part.to_str().unwrap().to_owned();
    assert_eq!(command.get_args().map(text).collect::<Vec<_>>(), wrapped.args);
    let given: Vec<(String, Option<String>)> =
        command.get_envs().map(|(name, value)| (text(name), value.map(text))).collect();
    let mut all: Vec<(String, Option<String>)> =
        env.into_iter().map(|(name, value)| (name, Some(value))).collect();
    all.sort();
    assert_eq!(given, all);
    assert_eq!(backend_name(&seatbelt()), "seatbelt");
}

/// `sandbox-exec` hands its own environment on: what a command is started with is all there is.
#[cfg(unix)]
#[test]
fn a_command_has_the_environment_it_is_given_and_no_other() {
    assert!(std::env::vars_os().count() > 1, "the test itself has an environment to keep out");
    let wrapped = Wrapped {
        program: PathBuf::from("/usr/bin/env"),
        args: Vec::new(),
        hidden: Vec::new(),
        env: vec![("ONLY".to_owned(), "this one".to_owned())],
        files: Vec::new(),
    };
    let output = wrapped.command().unwrap().output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "ONLY=this one\n");
}

#[test]
fn t3_no_network_is_a_denial() {
    let (_dir, root) = temp_root();
    let mut spec = work_spec(&root);
    let has = |profile: &str, rule: &str| profile.lines().any(|line| line == rule);
    let with = work_profile(&spec, &root);
    assert!(has(&with, "(allow network*)") && !has(&with, "(deny network*)"), "{with}");

    spec.network = false;
    let without = work_profile(&spec, &root);
    assert!(has(&without, "(deny network*)") && !has(&without, "(allow network*)"), "{without}");
}

#[test]
fn a_mount_at_another_path_is_refused() {
    let (_dir, root) = temp_root();
    let mut spec = work_spec(&root);
    spec.mounts[2].guest = PathBuf::from("/opt/repo");
    match work_wrapped(&spec, &root) {
        Err(SandboxError::Spec(sentence)) => {
            assert!(sentence.contains("no mount namespace") && sentence.contains("/opt/repo"))
        }
        other => panic!("expected a refusal of the specification, got {other:?}"),
    }
}

#[test]
fn what_bubblewrap_refuses_seatbelt_refuses() {
    let (_dir, root) = temp_root();
    let refused = |spec: &SandboxSpec, scratch: &Path| {
        let wrapped = wrap(&seatbelt(), spec, Path::new("true"), &[], scratch);
        matches!(wrapped, Err(SandboxError::Spec(_)))
    };
    let mut spec = work_spec(&root);
    assert!(!refused(&spec, &root));
    assert!(refused(&spec, Path::new("scratch")), "a relative folder for the profile");
    spec.mounts[2].host = PathBuf::from("repo");
    assert!(refused(&spec, &root), "a relative mount path");
}

#[test]
fn a_quote_in_a_path_stays_inside_its_string() {
    let (_dir, root) = temp_root();
    let odd = root.join("a \"quoted\\ name");
    std::fs::create_dir_all(&odd).unwrap();
    let mut spec = work_spec(&root);
    spec.mounts.push(mount(&odd, Access::ReadOnly));
    let profile = work_profile(&spec, &root);
    assert!(
        profile.contains(r#"(allow file-read* (subpath "<root>/a \"quoted\\ name"))"#),
        "{profile}"
    );
}
