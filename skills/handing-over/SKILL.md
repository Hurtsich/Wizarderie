---
name: handing-over
description: Commit work cleanly, write the closing comment, move the card to review, or ask instead of guessing.
read: when ready to hand over a card or blocked on a decision
duty: work
---

# Handing over a work card

Never end your turn while the card is still `in_progress` without an open frozen request: the supervisor nudges once and fails the run (`no_delivery`) on a second empty turn.

## 1. Before handing over

1. Re-read the card (`wzdr --json card show <id>`) and confirm every item in the description and recent comments is complete.
2. Check the project's `verify_cmd` (`wzdr --json project show <slug>`) and run it along with any checks named on the card.
3. Commit all intended changes on your card's branch (`card/<id>`) and make sure the worktree is clean (`git status --porcelain` prints nothing). The merge queue rejects a dirty worktree (`dirty_worktree`) and only merges committed state. Remove untracked temporary files before handing over.

## 2. Closing comment

Post a concise closing summary with `wzdr card comment <id> -`:

- **Changed**: what files and behaviour changed.
- **Verified**: exact commands run and their observed outputs (including tests shown red before a fix).
- **Not verified**: anything you could not test here, if applicable.

Keep scope strict. If you noticed an unrelated bug or improvement, file it separately:

```text
wzdr card propose "<short title>" -d "<what was observed and where>"
```

## 3. Move to review

Once the worktree is clean and the closing comment is posted:

```text
wzdr card move <id> review
```

Do not try to move a card to `done`: only the user or the lead (by delegation after approval) validates.

## 4. Asking instead of guessing

If the plan is ambiguous, contradicts the code, or requires a human choice, stop before writing code or moving to `review`:

1. Post what is unclear and what options exist via `wzdr card comment <id> <text>|-`.
2. Ask and freeze the card in one step:

```text
wzdr request ask <card> "<question>" --kind decision --option "<A>" --option "<B>" --freeze
```

Use `--kind trial` or `--kind validation` (without `--option`) when you need the user to run a test or confirm an environment step. End your turn once the frozen request is open; your session will resume after the user answers.
