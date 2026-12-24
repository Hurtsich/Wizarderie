---
name: handing-over
description: Commit work cleanly, write the closing comment, move the card to review, or ask instead of guessing.
read: when ready to hand over a card or blocked on a decision
duty: work
---

# Handing over a work card

Never end your turn while the card is still `in_progress` without an open frozen request: the supervisor nudges once and fails the run (`no_delivery`) on a second empty turn.

## 1. Before handing over

1. Re-read the card, its comments, and `why` (`wzdr card show <id>`, or `wzdr --json card show <id>`, `wzdr --json card comments <id>`, and `wzdr --json why <id>` for JSON) and confirm every item in the description and recent comments is complete.
2. Check the project's `verify_cmd` (`wzdr --json project show <slug>`) and run it along with any checks named on the card.
3. Commit all intended changes on your card's branch (`card/<id>`) and make sure the worktree is clean (`git status --porcelain` prints nothing). The board refuses the move to `review` while the worktree holds anything uncommitted, and names the files (`__pycache__/` or a build folder a test run left, say): commit what belongs to the card, delete what does not, or add it to `.gitignore` and commit that. The merge queue looks again (`dirty_worktree`) and only merges committed state. Never push: the board sends a validated branch wherever it goes.

## 2. Deliverables

When the card asks for a file somebody will use as it is (a document, an export, a build), deliver it: a
copy goes to the project's `deliverables/`, which your sandbox shows read-only. Only finals are delivered;
drafts and intermediate files stay in the card's kitchen, its `work/` folder:

```text
work=$(echo "$WZDR_CONTEXT"/../../../projects/*/work/"$WZDR_CARD"-*)
wzdr deliver "$WZDR_CARD" "$work/<file>" --element <domain>/<element> --what "<what it is>"
```

- A file of your worktree can be delivered too; an untracked one left there makes the worktree dirty.
- `<domain>` and `<element>` are `a-z`, `0-9` and `-`. Read what exists first: `deliverables/` is beside
  `work/`, under the same folder (`$work/../../deliverables`).
- Delivering a name the element already holds replaces that file; the old one is kept under `versions/`.
- Name the delivered files in your closing comment.

## 3. Closing comment

Post a concise closing summary with `wzdr card comment <id> -`:

- **Done**: what files and behaviour changed.
- **Verified**: exact commands run and their observed outputs (including tests shown red before a fix).
- **What is left**: any remaining steps, unverified checks, or follow-ups (write "None" if complete).

Keep scope strict. If you noticed an unrelated bug or improvement, file it separately:

```text
wzdr card propose "<short title>" -d "<what was observed and where>"
```

## 4. Move to review

Once the worktree is clean and the closing comment is posted:

```text
wzdr card move <id> review
```

Do not try to move a card to `done`: only the user or the lead (by delegation after approval) validates.

## 5. Asking instead of guessing

If the plan is ambiguous, contradicts the code, or requires a human choice, stop before writing code or moving to `review`:

1. Post what is unclear and what options exist via `wzdr card comment <id> <text>|-`.
2. Ask and freeze the card in one step:

```text
wzdr request ask <card> "<question>" --kind decision --option "<A>" --option "<B>" --recommend 1 --freeze
```

How to choose and write the request is the `asking` skill. Always pass `--kind`: `--kind decision --option … --option … --recommend <n>` for a choice (2 to 5 options, one of them recommended by its place from 1; your question says why), `--kind validation` to confirm ("is this good?"), or `--kind trial` to ask the user to try something ("try this"). If what you need is something only a human can do (an install, a login, a device, a push), ask it with `wzdr gesture <card> "<title>" -d - --freeze`. End your turn once the frozen request or gesture is open; your session will resume after the user answers, and you then say what you did with the answer: `wzdr request applied <id> -m "<note>"`.
