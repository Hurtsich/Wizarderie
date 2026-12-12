# The closing of I1: what the scenarios and the real run had to decide

Card C17 writes the nine scenarios of the plan's §18 as end-to-end tests and makes four facts on a real
harness. The plan says what to show, not how; these are the choices made on the way. What they gave is
`docs/plans/i1/acceptance.md`.

1. **Nine tests on the binary, two of them replayed in the page.** « Two of them in the page » is read as:
   all nine in `crates/wzdr/tests/e2e_scenarios.rs`, where the repository, the journal and the sandbox can be
   asserted, and S1 and S7 once more in `app/e2e/scenarios.spec.ts` for what only the page shows — a card
   that moves, thaws and is merged without a reload. The page tests name a button by its English label, as
   the other tests of the page do; everything else they select by `data-*` attributes.
2. **An agent's shell is a git hook of the throw-away repository.** The fake agent has no action that runs
   a command, and S2 needs one inside the sandbox. A `post-commit` hook the test puts in the repository is
   run by the fake agent's own `git commit`, in the run's sandbox, with the run's environment — no change of
   the product, and a true statement besides: a repository's hooks run in an agent's sandbox and never on
   the host (`docs/security.md`). An action `sh <command>` of the fake agent would say it more directly; it
   is left for the day a second scenario needs it.
3. **A commit after a run ended is the test's own.** In S3 the author's run is over when the branch must
   move: the test commits in the author's worktree with the role's identity. To put a commit *between* a
   validation and its merge, the test pauses the dispatcher (`dispatcher.paused`), not a `sleep`.
4. **S5 waits a real minute.** The trial of a suspended harness is due 60 s after the reset
   (`TRIAL_MARGIN_MS`) and the binary has no clock to move: the test asks for a reset in two seconds and waits.
   Nothing wakes the dispatcher at that instant — a tick does, at the next event or within 30 s — so the test
   makes an event once the instant has passed, and asserts that nothing started before. The suite's time is
   that one test: a little over a minute.
5. **S6 stops the server twice, once by killing it.** `wzdr stop` closes the runs itself and the next start
   finds nothing open; a kill leaves them open for the start to close. Two stops also show that none is
   charged to the card: the one retry of a machine failure would have been spent by the first.
6. **S7's racing claim is made on the store.** No route claims a run; the dispatcher does. The test opens
   the store beside the running server, as the test of the command line already does, and claims with a
   launch decided before the freeze. The refusal is the store's `Conflict`, the error the API maps to 409.
7. **S9 opens the database with SQLite.** « Somebody edited a merged migration » and « a database of
   version 1 » cannot be made through the store: `rusqlite` becomes a test dependency of the binary's crate
   (already pinned for the store, no new dependency of the workspace). The rule that only `wzdr-store` opens
   the database stands for the product; this test plays the person who breaks it. The edited migration is
   played from the database's side — the recorded checksum is changed — since a test cannot rebuild the
   binary from an edited file; the store's own unit test plays the other side.
8. **The real run links the dedicated login, and copies nothing.** A throw-away home whose
   `harness/claude-code` is a link to the folder of the user's gesture; the server on a port of its own; the
   roles on the cheapest model; `run.max_secs` at ten minutes as the ceiling of a session that would not end.
   The lead's validation is made with the lead's token from a command line and written as such: the two
   facts that need an interactive session are left, with their steps, to whoever has the application open.
9. **« Carried to the plan of I2 » is a page.** No plan of I2 exists to carry a point to:
   `docs/plans/i2/carried.md` holds each one under a name, and is deleted by the plan of I2 once it has taken
   them. (Done on 2026-12-12: `docs/plans/I2.md`, §14.)
