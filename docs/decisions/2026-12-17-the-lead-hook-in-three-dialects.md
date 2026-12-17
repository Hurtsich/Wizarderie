# The lead's hook in three dialects, and a specification that is version 0 until it is written

Date: 2026-12-17 · Card: C31 (I3)

## Context

Plan §11 gives the lead's hook two more dialects, `agy`'s `Stop` and Hermes's per-turn hook, and says each is
a pure function of what `stop_hook` computes today. It does not say what Hermes's hook does when the board has
nothing to say but the watch is not armed, nor which author a project's specification has before anybody saved
one.

## Decision

- **One computation, three printings.** `hook_said` (`crates/wzdr/src/cmd/lead.rs`) reads the payload, reports
  the session named by the dialect's own field (`session_id` for Claude Code and Hermes, `conversationId` for
  `agy`), and answers the digest, or the order to arm the watch, or nothing. `stop_output` and `turn_output`
  are the pure functions that print it. `claude` stays the default of `--format`, so every command line written
  before means what it meant.
- **Hermes's hook never orders the watch.** A hook of each turn cannot refuse to stop, and « arm the watch » on
  every turn would be noise: the Hermes dialect prints `{"context":…}` for a digest and nothing otherwise. The
  lead's prompt already tells the session to run `wzdr wait`.
- **Version 0 is written by the board.** A project with no specification reads as version 0, empty, author
  `system`, at the project's creation instant; no row is stored for it, so a first save names `base_version` 0
  like any other and the history lists only what was saved.
- **A clap enum's variants carry no doc comment** when a page of `docs/cli.md` compares the flags of the
  command: a doc comment makes `--help` print each possible value on a line starting with `-`, which the test
  reads as a flag.
- **`--version` is a flag of `wzdr project spec`** as the plan names it. The test of `docs/cli.md` treats the
  word as clap's own, so the page names it in prose beside the command's line, not inside the backticks of a
  `wzdr …` span.

## Consequences

A fourth dialect is one more variant and one more pure function. A Hermes lead whose watch is not armed is
not told so by the hook, only by its prompt; C41's trial says whether that is enough.
