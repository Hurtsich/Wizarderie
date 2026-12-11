# `make check` plays the desktop shell, and skips it aloud without Tauri's libraries

The plan of I1 (§15) kept `check-app` out of `check` and said it never skips. The merge plays `make check`, then
`make e2e` for the diff's family, never `make check-app`: `wzdr-app` could stop compiling, or a test of it go red,
and a card merged green. C15 did (`check: OK` while only its author and its QC had built the shell).

- **`check` has an `app` step** (after `test`, before `deps`): `make check-app-if-possible`. `clippy` and `test`
  still `--exclude wzdr-app`, so that a machine without the libraries compiles and tests everything else.
- **Without the libraries the step skips and says so**, in the log and on the gate's own output (the `::note`
  convention of `scripts/logged.sh`): `desktop shell NOT checked, missing system library: <names>`. The gate then
  ends `check: OK` as before. A missing `pkg-config` counts as a missing library; macOS has no probe and always plays it.
- **`check-app` named on its own still refuses**, naming the library (C0 test 5, unchanged). Both read one probe
  (`find_missing`, over `TAURI_LIBS`), so the list is written once.

## Why skip rather than refuse

Measured on 11/12/2026 on the merge host: with the libraries, `check-app` takes 66 s cold and under 1 s warm (the
card's build folder is warm after its author's `make check`); with them hidden from `pkg-config`, `cargo clippy -p
wzdr-app` dies in the build script of `glib-sys` with « Package glib-2.0 was not found », far from any hint.

Who runs `make check` without them: the Hermes image (`pkg-config` and the `libwebkit2gtk-4.1-0` runtime, no `-dev`
package) in which Hermes agents and QCs work, and a contributor who never touches the shell (CONTRIBUTING asks for
the libraries « for the desktop shell only », and C0 test 1 wants `make check` green on a fresh clone). A refusal
would turn every one of their checks red for a crate they did not change.

## What it leaves open

The merge host has the libraries, so its `make check` plays the shell. Should it lose them, the merge goes on
green and says so only in its log, as the note above. A merge that must never skip would need the gate to refuse
a diff that touches `app/src-tauri` or `crates/wzdr-pty` when the libraries are missing; not done, nothing so far
needs it.

This supersedes the `check-app` row of §15 of `docs/plans/I1.md`, which is updated to match.
