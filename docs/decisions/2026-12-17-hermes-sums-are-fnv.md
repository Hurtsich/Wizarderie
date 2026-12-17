# The sums of a card's home are FNV-1a, not a hash of a dependency

Date: 2026-12-17 · Card: C32 (I3)

## Context

A card's home of Hermes is made by copying three files of the tool's home (`config.yaml`, `.env`,
`auth.json`). At each run a file is copied again only if the tool's file changed since the copy, so that a
credential the card's own sessions renewed is kept (plan §10.3). That needs a sum of each file, recorded at
the copy. `sha2` is in the workspace but not in `wzdr-harness`'s dependencies, and GC13 says I3 adds none.

## Decision

The sum is FNV-1a (64 bits) over the bytes, and the length, as hex: ten lines of Rust in `hermes.rs`. It
answers « did this file change since I copied it », nothing else: the sums sit in `sums.json` beside the
card's home, with the files they describe, and protect nothing. Stable across Rust versions, unlike
`DefaultHasher`, whose algorithm is not specified.

## Consequences

A change that keeps both the length and the 64-bit hash is not seen: it needs a collision made on purpose
against a file the user owns. If a sum is ever needed to protect something, it is `sha2`, and a decision.
