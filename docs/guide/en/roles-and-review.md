# Roles and review

A card is worked by a role, read by another, and validated by you (or by the lead).

```figure
roles-schema
```

## Roles and instances

A **role** has a duty (`work` or `review`), a harness, optionally a model and an effort, a prompt, skills, a `max_instances` cap, a network mode (`host` or `none`) and a sandbox setting (`enforced` or `off`). Three are built in:

| Role | Duty | Instances at once |
|---|---|---|
| `worker` | work | 2 |
| `researcher` | work | 1 |
| `qc` | review | 2 |

Each run takes the lowest free instance number of its role (`worker-1`). A card can also be given to `user` or `lead`; the dispatcher then starts nobody.

## Who reviews

A card that names no reviewer gets the first active review role that `review.cross_harness` allows. The **author's harness** is the one of the card's last work run.

| Value | Effect |
|---|---|
| `off` | any review role may review |
| `prefer` (default) | another harness is picked when one is available |
| `require` | a review from the author's harness is refused |

The verdict is `approve` or `changes` (`changes` needs a comment):

```sh
wzdr card review 1 changes -m "The greeting is misspelled."
```

```figure
roles-graph
```

## Who validates

`approve` does not finish the card: it stays in `review`, marked approved, until someone moves it to `done`. That is you, or the lead when `delegation` is on, the card was approved by someone else than the lead, it is not frozen, nothing is running on it and its branch has not moved since the approval ([delegation](../../workflow.md#validation-by-delegation)).

```figure
delegation-graph
```

Change a role's harness or model in **Settings → Roles** or with `wzdr role set` ([Extending](extending.md)).

## Read next

- [Runs](runs.md) — what a run does.
- [Worktrees and merge](worktrees-and-merge.md) — after validation.
