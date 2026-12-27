# Runs

A **run** is one session of an agent on one card, started by the dispatcher in a sandbox.

```figure
runs-schema
```

## Why a card waits

Every card has exactly one reason to start or not. Ask for it:

```sh
wzdr why 1
```

It may be in the backlog, frozen, waiting for an answer, for a free slot (`dispatcher.max_runs`, a role's `max_instances`), for a harness that is unavailable or suspended, for a sandbox, or for your validation. The full list is in [the workflow reference](../../workflow.md#why-a-card-starts-or-does-not).

## How a run ends

A run ends `succeeded`, `failed` or `stopped`, with one cause. The end moves the run, never the card: commits and comments stay.

```figure
runs-graph
```

| End | Examples of cause | What happens next |
|---|---|---|
| `succeeded` | delivered, asked, merged | the card's new state decides |
| `failed`, the machine | time limit, sandbox, launch | tried once more |
| `failed`, the harness | login refused, usage limit | the harness is suspended, then tried again |
| `failed`, the agent | no delivery, a refused tool | nothing starts; the lead is told |
| `failed`, a merge | conflict, failing check | the card goes back to its author |
| `stopped` | by you, a freeze, the server stopping | resumed or relaunched |

To give a card another try after a failure: `wzdr card relaunch <id>`.

## Freeze

A **freeze** holds a card in its column with a reason; a running session is told to commit what is sound and end. It lifts by hand, or by itself when the listed cards are done and merged, or the linked request is answered.

```sh
wzdr card freeze 1 -m "waits for the new API" --until-card 2
wzdr card unfreeze 1
```

```figure
freeze-graph
```

## Follow a run

A card's panel shows a line of what its agent is doing, and **Show log** opens the thread: what it says, its commands with their results folded, the files it wrote, the end; **Show the raw log** shows the harness's own lines, their invisible characters written by their code. You can also write to it, or stop it:

```sh
wzdr runs --active
wzdr run log 1 --tail 50
wzdr run message 1 "Also update the README."
wzdr run stop 1
```

A message is *written* to the session, *queued* when the session has not taken it yet, or *not delivered* and kept as a comment. The token count of a run includes what the provider reads again from its cache; the cost appears when the harness gives it.

## Read next

- [When it needs you](asking-you.md) — a run that asks.
- [Settings and operations](settings-and-operations.md) — incidents and consumption.
