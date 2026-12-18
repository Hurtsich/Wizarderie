# Skills and prompts

These files are embedded in the `wzdr` binary. Each `SKILL.md` is synced to `<home>/skills/` on startup (keeping user edits in place and writing updates as `SKILL.md.new`); role prompts are seeded into the database when empty, and the lead prompt is passed to the lead session. Every text speaks only of `wzdr` and git so it applies unchanged across harnesses.

## Skills (`skills/<name>/SKILL.md`)

| Skill | Duty | When read | Purpose |
|---|---|---|---|
| [`board/SKILL.md`](board/SKILL.md) | `any` | `always` | Board commands by duty, `--json` for reading, exit codes |
| [`asking/SKILL.md`](asking/SKILL.md) | `any` | `when you need the user: a choice, a trial, a look, or something only a human can do` | Which of decision, trial, validation or gesture; the source JSON of each; after the answer, `request applied`; mentions |
| [`handing-over/SKILL.md`](handing-over/SKILL.md) | `work` | `when ready to hand over a card or blocked on a decision` | Clean commit, closing comment, `move review`, `request ask --freeze` |
| [`reviewing/SKILL.md`](reviewing/SKILL.md) | `review` | `always` | Inspect card and diff in review worktree, run checks, post verdict |
| [`git-in-a-card/SKILL.md`](git-in-a-card/SKILL.md) | `work` | `when working with git in your worktree` | Worktree mounts, refused commands (`stash`, `gc`, `main`), alternatives |

### Front-matter format

Each `SKILL.md` starts with YAML front-matter containing four keys:

```yaml
---
name: <skill-name>
description: <one-line summary>
read: always | when <case>
duty: work | review | any
---
```

- `name` matches the folder name (`skills/<name>/SKILL.md`).
- `description` summarizes what the skill covers.
- `read` is either `always` or `when <case>`, used directly when building a run's prompt.
- `duty` filters which runs receive the skill (`work`, `review`, or `any`).

### Adding a skill of your own

Create `<home>/skills/<name>/SKILL.md` with the four front-matter keys above (`name`, `description`, `read`, `duty`). An upgrade never overwrites or removes a skill of your own (and keeps your edits to embedded skills in place, writing the newer text beside them as `SKILL.md.new`).

Two size limits apply:
- `8 000` bytes (`MAX_SKILL_BYTES`) per `SKILL.md`
- `12 000` bytes (`MAX_ALWAYS_BYTES`) total for all `read: always` skills of a single duty (`work` or `review`, including `any`)

The build checks the embedded set against both limits; for a skill of your own, `wzdr skills` reports any skill or duty over the limit, though runs still receive it.

## Prompts (plain text, no front-matter)

- [`roles/worker.md`](roles/worker.md) — built-in `worker` role prompt
- [`roles/researcher.md`](roles/researcher.md) — built-in `researcher` role prompt
- [`roles/qc.md`](roles/qc.md) — built-in `qc` role prompt
- [`lead/PROMPT.md`](lead/PROMPT.md) — interactive lead session prompt (commands, `wzdr wait` watch, answers to apply, notes, validating by `wzdr why`, writing cards)
