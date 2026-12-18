# What the operations figures count where the plan did not say

Date: 2026-12-18 · Follows plan I4 §8

## Context

`wzdr_core::ops` computes the pages of the operations tab. The plan gives their tables; a few cases are not
in them.

## Decision

- **A median and a ninth decile are nearest ranks**, not interpolations: each figure is a duration that
  happened. The median of an even number of durations is the lower of the two middle ones.
- **A review is a run that gave its verdict** (`delivered`). The wait for a validation starts at the end of
  the last such run before it: a review that failed reviewed nothing. The work run that handed over is, the
  same way, one that ended `delivered`.
- **Consumption lists a harness that tells a window**, though no run of the period was its own (0 run, no
  cost): the window is there to be read whatever the period.
- **A limit is one incident a harness**, whether its runs, its windows or both say it. It lifts no sooner
  than the latest of the dispatcher's next trial and the windows' resets. A window that refuses and names no
  reset is believed until another reading.
- **A harness that is not available** is failing in the diagnostic when an active role runs on it, a warning
  when none does; an available one is ok, used or not.

## Consequences

A window that refuses with no reset keeps its incident open until a run or a status command replaces the
reading. A harness that was never logged in and that no role uses shows one warning.
