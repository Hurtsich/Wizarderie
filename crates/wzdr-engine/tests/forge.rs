//! The forge's program, with a script in its place that plays what the real one prints.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use wzdr_core::config::Config;
use wzdr_engine::forge::{self, PullState};

const URL: &str = "https://forge.invalid/owner/repo/pull/10";

struct Program {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

/// A script that prints `out` and `err` and exits with `code`; `--version` answers `version`.
/// Written by a shell, so that no descriptor of this process holds a file that is run.
fn program(version: &str, out: &str, err: &str, code: i32) -> Program {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    std::fs::write(dir.path().join("out"), out).unwrap();
    std::fs::write(dir.path().join("err"), err).unwrap();
    let text = format!(
        "#!/bin/sh\nd='{}'\n\
         if [ \"$1\" = --version ]; then echo 'gh version {version} (2024-01-01)'; exit 0; fi\n\
         cat \"$d/out\"; cat \"$d/err\" >&2; exit {code}\n",
        dir.path().display()
    );
    let path = dir.path().join("gh");
    let mut write = Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod +x \"$1\"", "sh"])
        .arg(&path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    write.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(write.wait().unwrap().success());
    Program { _dir: dir, path }
}

fn open(said: &Program) -> Result<String, String> {
    forge::open(&said.path, "git@forge.invalid:owner/repo", "main", "card/9-f6a4b0d2", "t", "body")
}

fn state(out: &str) -> Result<PullState, String> {
    let said = program("2.45.0", out, "", 0);
    forge::state(&said.path, URL)
}

#[test]
fn t05_the_program_s_answers_are_read_as_they_were_measured() {
    let opened = program("2.45.0", &format!("{URL}\n"), "", 0);
    assert_eq!(open(&opened).unwrap(), URL);
    let already = format!(
        "a pull request for branch \"card/1\" into branch \"main\" already exists:\n{URL}\n"
    );
    assert_eq!(open(&program("2.45.0", "", &already, 1)).unwrap(), URL);

    let refused = "pull request create failed: GraphQL: No commits between main and card/7\n";
    assert_eq!(open(&program("2.45.0", "", refused, 1)).unwrap_err(), refused.trim_end());
    let odd = open(&program("2.45.0", "Sure, done!\nmore\n", "", 0)).unwrap_err();
    assert!(odd.contains("not understood: Sure, done!") && !odd.contains("more"), "{odd}");

    let view = |state: &str, commit: &str, mergeable: &str| {
        format!(
            r#"{{"baseRefName":"main","files":[{{"path":"src/a.txt","additions":1}}],"mergeCommit":{commit},"mergeable":"{mergeable}","state":"{state}"}}"#
        )
    };
    let open_as = |mergeable| state(&view("OPEN", "null", mergeable)).unwrap();
    assert_eq!(open_as("MERGEABLE"), PullState::Open { conflicts: false });
    assert_eq!(open_as("UNKNOWN"), PullState::Open { conflicts: false });
    assert_eq!(open_as("CONFLICTING"), PullState::Open { conflicts: true });
    assert_eq!(state(&view("CLOSED", "null", "UNKNOWN")).unwrap(), PullState::Closed);
    let merged = state(&view("MERGED", r#"{"oid":"dd7f955"}"#, "UNKNOWN")).unwrap();
    let expected = PullState::Merged {
        sha: "dd7f955".into(),
        base: "main".into(),
        files: vec!["src/a.txt".into()],
    };
    assert_eq!(merged, expected);
    for unknown in ["no json\nsecond", "{\"state\":\"DRAFT\"}", &view("MERGED", "null", "UNKNOWN")]
    {
        let error = state(unknown).unwrap_err();
        assert!(error.contains("not understood"), "{error}");
    }
}

#[test]
fn t05_a_program_that_is_old_or_missing_is_said() {
    let mut config = Config::initial();
    let found = |config: &Config| forge::program(config, &[]);
    assert!(found(&config).unwrap_err().contains("no `gh`"));
    let old = program("2.44.9", "", "", 0);
    config.forge.program = Some(old.path.display().to_string());
    assert!(found(&config).unwrap_err().contains("older than 2.45.0"));
    let good = program("2.100.0", "", "", 0);
    config.forge.program = Some(good.path.display().to_string());
    assert_eq!(found(&config).unwrap(), good.path);
    config.forge.program = Some("/nonexistent/gh".into());
    assert!(found(&config).unwrap_err().contains("/nonexistent/gh"));
    // Named by nothing, `gh` is looked for on the path.
    config.forge.program = None;
    let dir = good.path.parent().unwrap().to_owned();
    assert_eq!(forge::program(&config, &[dir]).unwrap(), good.path);
}
