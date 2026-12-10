# Readings the dispatcher makes where the plan is silent

**Context.** §8 and §11.3 of the plan leave a few cases open that `dispatch::plan`, `dispatch::suspension`
and `lead::notices` have to answer.

**Decisions.**

- **The provider's reset instant** is believed when it was still to come *at the loss*, not at the time of
  asking. The plan says « when it is in the future »; judged against the clock, the reset is past by the time
  « reset + 60 s » arrives, so the trial would fall back to the back-off — later than announced when the reset
  is near — and the instant announced would never be reached. `suspension` therefore does not use `now`.
- **`losses`** counts every loss of the series, errors included: the first trial after three `harness_error`
  comes 2 400 s after the third.
- **Suspension** follows §8.3 to the letter: the newest loss decides between « one is enough »
  (`harness_auth`, `harness_limit`) and « three in a row » (`harness_error`). So a trial that ends
  `harness_error` after a usage limit lifts the suspension; the next `harness_limit` holds it again. A good
  run lifts every loss that ended before it started, whatever order the runs ended in.
- **`awaiting_answer`** replaces `already_ran` when the entry's last run ended `asked` and the request is
  still open. A request alone does not hold a card: freezing does.
- **Every `done` card not yet merged asks for its merge**, a branch with nothing ahead included: the first
  step records `nothing_to_merge` (see `2026-12-10-merge-queue.md`, which changed this).
- **`harness_suspended`** needs a harness's name, which `run.ended` does not carry: it is read from the reason
  of a held card, else from the batch's `run.started`. A `harness_error` gives the notice only when a card is
  held for it.
- **An assignee or reviewer that is a role of the other duty** is `role_unknown`.
