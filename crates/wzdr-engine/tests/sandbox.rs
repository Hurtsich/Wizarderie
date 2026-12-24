#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The state of the sandbox as the engine holds it: a self-test is believed for a while — a success
//! too, so a sandbox that breaks under a running server is found by the next read, and one that
//! mends closes its incident, with no restart of the server (S32's old trick).
//!
//! Alone in its own file: the stand-in sandbox program is put first on the process's `PATH`, and no
//! test of another file may run under it.

mod support;

use std::time::Duration;

use support::Rig;
use wzdr_core::ports::EnginePort;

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
