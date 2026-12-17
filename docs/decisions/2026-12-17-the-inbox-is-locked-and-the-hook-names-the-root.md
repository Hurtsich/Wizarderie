# The inbox is written under a lock, and the agy hook knows a sub-agent by its parent

Date: 2026-12-17 · Card: C30 (I3)

## Context

The inbox of a run (`<run>/steer/inbox`) is taken by renaming the file and making an empty one. Plan §10.2
says a line appended meanwhile lands in the new file. Measured on the first version of `steer::drain`, it
does not always: a writer that opened the file *before* the rename and wrote *after* the reader had read the
renamed file writes into a file nobody reads — 1 run of 3, with two readers and one writer.

The plan also says `wzdr hook steer --format agy` prints `{}` « for a sub-agent's call (its conversation is
not the root one) » without saying how the payload names it; no payload of `agy` has been measured yet (X3).

## Decision

- `steer::append` takes an exclusive lock on the file it opened (`File::lock`, std) and writes only if that
  file is still the one at the path; otherwise it opens again. `steer::drain` locks the renamed file before
  it reads it, so it waits for a writer that holds it. A reader in another language (Hermes's plug-in,
  Python) does the same with `fcntl.flock`. No dependency.
- The agy hook reads a payload as a root call when `rootConversationId` is absent, empty or equal to
  `conversationId`; a call whose two differ is a sub-agent's and prints `{}` with the inbox left alone. Measured
  by X3 (`docs/plans/i3/agy.md`, T8): a sub-agent's payload names **no** parent — the first version of this
  decision read `parentConversationId`, a key the program never sends, and a sub-agent took the root's message.
  A payload that is not a JSON object is nothing. Only `is_root` in `crates/wzdr/src/cmd/hook.rs` carries the rule.

## Consequences

A message is never lost to a rename, and taken once between two readers (test 2 of C30 hammers it). The
sub-agent rule is measured on six real payloads; a payload that names no root is read as the root's, so the failure mode stays a message handed to a sub-agent, never a lost one.
