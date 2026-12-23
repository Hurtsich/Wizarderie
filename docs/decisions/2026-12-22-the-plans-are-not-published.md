# The plans are not published; the pages and the code stand without them

Date: 2026-12-22. Decided by the user, before the first push.

## Context

The tool is built in increments, each on a written plan: its design, its cards, and beside it what was
measured before and what was run at its closing — some 150 000 words. They are working papers. They were written
on a private installation, for the sessions that built the tool, and a reader of this repository needs none of
them to use the tool or to change it. A human had to read them before they were published; the user chose to
keep them out instead.

## Decision

- **No commit of this repository holds a plan.** They live in a repository of their own, which is never pushed.
- **The pages say the thing themselves.** What a page took from a plan — a fact measured, the steps of a trial,
  the table of what each crate may touch — is written in the page. Nothing here links to a plan nor gives a path
  into their folder: `scripts/public-check.sh`, the last step of `make check`, refuses both.
- **`make check` no longer checks the plans.** That check goes with them. The code and the pages keep theirs.
- **The citations stay, as names.** Comments, tests and decisions cite the plans in some three hundred places:
  they say where a line comes from.

## Reading a citation

| It says | It is |
|---|---|
| « plan §10.4 », « §9.2 of the plan of I2 » | a section of an increment's plan (I1 to I4), its design |
| « GC11 » | a rule every card obeys; the ones that still hold are in `CONTRIBUTING.md` |
| « M12 », « N1 », « Q3 », « V4 » | a measure made before the plan of I1, I2, I3, I4 |
| « X2 », « X3 » | an experiment, one per question that a measure left open |
| « C17 », « G2 » | a card, a gesture asked of the user |
| « S14 » | a hostile scenario; its test is in `crates/wzdr/tests/e2e_*.rs` |
| « P2 », « K5 » | a question the user settled, a choice of the plan; see the « open points » in this folder |

Where a citation and a page of `docs/` differ, the page is right.

## Consequences

A reader cannot open what a citation names. A fact worth more than its provenance goes in a page, not in a
citation. A new plan is written in the plans' repository, and a change here cites it by name only.
