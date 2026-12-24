#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The state of the sandbox as the engine holds it: a self-test is believed for a while — a success
//! too, so a sandbox that breaks under a running server is found by the next read, and one that
//! mends closes its incident, with no restart of the server (S32's old trick).
//!
//! Alone in its own file: the stand-in sandbox program is put first on the process's `PATH`, and no
//! test of another file may run under it.

mod support;

use std::path::Path;
use std::time::Duration;

use support::{Rig, send, wait};
use tokio::sync::Mutex;
use wzdr_core::dispatch::plan;
use wzdr_core::model::{EndCause, RunKind, SandboxMode};
use wzdr_core::ports::EnginePort;
use wzdr_core::snapshot::{Launch, Why};

/// The tests of this file share the process's PATH: one at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::const_new(());

/// Writes a sandbox program that answers `--version`, says all is well while no file says
/// otherwise, and refuses with `refusal` while one does — S32's stand-in, for the engine itself.
/// It never sandboxes anything: what is tested here is what the engine believes of it, not a run.
fn stand_in(rig: &Rig, refusal: &str) -> std::path::PathBuf {
    let bin = rig.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let broken = rig.root.join("sandbox-is-broken");
    std::fs::write(
        bin.join("bwrap"),
        format!(
            "#!/bin/sh\nif [ -e '{broken}' ] && [ \"$1\" != --version ]; then echo 'bwrap: {refusal}' >&2; \\\n             exit 1; fi\nexit 0\n",
            broken = broken.display()
        ),
    )
    .unwrap();
    let mut mode = std::fs::metadata(bin.join("bwrap")).unwrap().permissions();
    use std::os::unix::fs::PermissionsExt as _;
    mode.set_mode(0o755);
    std::fs::set_permissions(bin.join("bwrap"), mode).unwrap();
    // The engine reads the sandbox program from the process's own `PATH` (wzdr-sandbox's `detect`).
    let path = std::env::var_os("PATH").unwrap_or_default();
    let ahead = format!("{}:{}", bin.display(), path.to_string_lossy());
    // SAFETY: the tests of this file are the process's only threads when it runs.
    unsafe { std::env::set_var("PATH", ahead) };
    broken
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_that_breaks_under_a_running_server_is_found_by_the_next_read() {
    let _one_at_a_time = ONE_AT_A_TIME.lock().await;
    let rig = Rig::new();
    let refusal = "setting up uid map: Permission denied";
    let broken = stand_in(&rig, refusal);
    let engine = rig.start();
    // The tests cannot wait SANDBOX_OK_FOR_MS.
    engine.set_sandbox_ok_for_ms(300);

    // A self-test that passes is believed for its while.
    let read = engine.diag_facts(false, false).unwrap();
    assert!(read.sandbox.ok, "the stand-in passes: {:?}", read.sandbox);

    // It breaks while the server runs. Within its while the old answer holds…
    std::fs::write(&broken, "").unwrap();
    let soon = engine.diag_facts(false, false).unwrap();
    assert!(soon.sandbox.ok, "a passed self-test is believed for its while");

    // …and the next read after it says the refusal, with no restart of the server.
    let found = wait_for(Duration::from_secs(10), || {
        let read = engine.diag_facts(false, false).unwrap();
        (!read.sandbox.ok).then_some(read.sandbox)
    })
    .await;
    assert!(found.detail.contains(refusal), "the page's own read finds it: {found:?}");

    // It mends: the failure holds for PROBE_FOR (a broken sandbox is not tried at every read), and
    // the read after that closes the incident by itself.
    std::fs::remove_file(&broken).unwrap();
    let still = engine.diag_facts(false, false).unwrap();
    assert!(!still.sandbox.ok, "a failed self-test is believed for a while");
    engine.shutdown().await;
}

/// A sandbox program that answers nothing, not even `--version`.
fn absent(program: &Path) {
    std::fs::write(program, "#!/bin/sh\nexit 1\n").unwrap();
    executable(program);
}

/// A sandbox program that answers `--version` and passes the wrapped command through, `--` apart.
fn mended(program: &Path) {
    std::fs::write(
        program,
        "#!/bin/sh\ncase \"$1\" in --version) echo 'bubblewrap 0.11.0'; exit 0;; esac\n\
         while [ $# -gt 0 ]; do if [ \"$1\" = -- ]; then shift; exec \"$@\"; fi; shift; done\nexit 1\n",
    )
    .unwrap();
    executable(program);
}

fn executable(program: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let mut mode = std::fs::metadata(program).unwrap().permissions();
    mode.set_mode(0o755);
    std::fs::set_permissions(program, mode).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_mended_while_the_server_runs_is_found_by_the_next_launch() {
    let _one_at_a_time = ONE_AT_A_TIME.lock().await;
    // The sandbox's program is absent when the server starts: the card waits, and the reason names
    // the sandbox. The user installs the package — the program answers now —, and the next launch
    // attempt finds it: the run starts, with no restart of the server.
    let rig = Rig::with(SandboxMode::Enforced);
    let bin = rig.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = bin.join("bwrap");
    absent(&program);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let ahead = format!("{}:{}", bin.display(), path.to_string_lossy());
    // SAFETY: the tests of this file are the process's only threads when it runs.
    unsafe { std::env::set_var("PATH", ahead) };
    let engine = rig.start();

    // No sandbox runs: the card is not launched, and the reason names the sandbox.
    let card = rig.card();
    let up = rig.work(card).join("up");
    rig.harness
        .then(card, format!("started; echo up > {}; read -r told; turn; hold", up.display()));
    let why = wait("the card to wait for its sandbox", || {
        let why = plan(&engine.snapshot().unwrap()).why;
        why.get(&card).filter(|why| matches!(why, Why::SandboxUnavailable { .. })).cloned()
    })
    .await;
    assert!(matches!(why, Why::SandboxUnavailable { .. }), "{why:?}");
    assert!(rig.store.runs(Some(card), false).unwrap().is_empty(), "no run was launched");

    // The program is mended. The next launch attempt looks for it again: the run starts through it.
    mended(&program);
    engine.claim_all(&[Launch {
        card,
        kind: RunKind::Work,
        role: Some("worker".into()),
        instance: Some(1),
        harness: Some("script".into()),
        entry_seq: rig.load(card).entry_seq,
        resumed_from: None,
        session: None,
        sandboxed: true,
        trial: false,
    }]);
    let run = rig.run(card, 0).await;
    rig.read(&up).await;
    rig.deliver(&run);
    send(&engine, run.id, "go").await;
    let run = rig.ended(run.id).await;
    assert_eq!(run.cause, Some(EndCause::Delivered), "the run went through the mended sandbox");
    engine.shutdown().await;
}

/// Polls until `found` answers, within a bound of the test's own.
async fn wait_for<T>(bound: Duration, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = std::time::Instant::now() + bound;
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(std::time::Instant::now() < deadline, "waited in vain for the sandbox to be found");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
