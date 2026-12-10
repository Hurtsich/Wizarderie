# Workflow

Who may do what on a card, and when. The rules are the pure functions of `crates/wzdr-core/src/rules.rs`;
the words between backticks are the ones the code, the API and the database use.

```
backlog ──▶ todo ──▶ in_progress ──▶ review ──▶ done ──▶ (merged)
                         ▲              │
                         └── changes ───┘        done ──▶ in_progress : sent back by the merge queue
```

A card's column is its `status`: `backlog`, `todo`, `in_progress`, `review` or `done`.

## Who acts

| Actor | Known by | What it is |
|---|---|---|
| `user` | the user's token | the human, who may do everything |
| `lead` | the lead's token | the one interactive session: scopes, orders cards, validates by delegation |
| agent, `<role>-<instance>` | a run's token | one run of a role on one card; it acts on that card only |
| `system` | no token | the server itself: the claim, a thaw, a return by the merge queue |

## Who may do what

| Act | user | lead | agent |
|---|---|---|---|
| Create a card, in any column but `done` | yes | yes | a proposal only, which goes to the backlog |
| Edit a card | yes | yes | no |
| Move among `backlog`, `todo`, `in_progress`, `review` | yes | yes | from `in_progress` to `review`, its own card, from a work run |
| `todo` to `in_progress` when a run starts | | | by the claim, in the agent's name (journaled `by_claim`) |
| Take a card (assign it to oneself, in progress), unless it is `done` | yes | yes | no |
| Move to `done`: validate | yes | by delegation | no |
| Move out of `done`: reopen | yes | no | no |
| Comment | yes | yes | its own card |
| Give a verdict | yes | unless it is the assignee | from a review run on that card |
| Freeze, thaw | yes | yes | its own card |
| Relaunch | yes | yes | no |
| Stop a run, message a run | yes | yes | no |
| Ask a request | yes | yes | on its own card |
| Deliver a file | yes | yes | for its own card |
| Answer a request | yes | no | no |
| Withdraw a request | yes | yes | one its run asked |
| Accept or dismiss a proposal | yes | yes | no |
| Archive a card | yes | a card that is not `done` | no |
| Change roles, settings, projects; lift a harness's suspension | yes | no | no |
| Read anything | yes | yes | yes |

## Refusals

A refusal is `invalid` (400, the request is wrong), `forbidden` (403, this actor may not),
`not_found` (404), `conflict` (409, not in this state) or `internal` (500), and its sentence says what
would make the act pass. The actor is judged first, then the card's state, then the content of the request.

Whatever the act:

- nothing changes on an archived card (409);
- the assignee and the reviewer are never the same (400);
- an assignee is `user`, `lead` or an active role of duty work, a reviewer `user`, `lead` or an active role
  of duty review (400);
- a parent is a card of the same project, and parents make no cycle (400). `rules.rs` sees the direct parent
  only: the store compares the project of a new card's parent and follows the chain for longer cycles;
- a card with a sub-card that is neither `done` nor archived is not validated, by anybody, nor archived (409):
  nothing cascades, a parent is closed after its children.

## What a move does

| Move | Also |
|---|---|
| into `todo` or `review` | the card gets a new entry: it asks for a run again |
| into `review` | the verdict in force is cleared |
| to `done` | the validation is recorded with the branch's tip, and the entry is new (the merge is a run). A frozen card is thawed (the user only). A run still active gives a warning |
| out of `done` | the validation and the verdict are cleared; what was merged stays recorded |
| to the card's own column | only its position changes |

A « changes » verdict, a relaunch and the answer to the request a card is frozen on give a new entry too.
Changing a card's reviewer clears the verdict in force.

## Review

A verdict is given while the card is in `review` (409 otherwise), by anybody but the assignee.

- `approve` makes the card `approved`; it stays in `review`, and the commit that was read is recorded.
- `changes` needs a comment (400), makes the card `changes_requested`, sends it back to `in_progress` and
  counts one round. After two rounds the author is launched again; the third launches nothing.
- An approved card gets no other verdict until it enters `review` again.

The setting `review.cross_harness` says whether the reviewer must run on another harness than the author's,
which is the harness of the card's last work run:

| Value | An agent of the author's harness |
|---|---|
| `off` | may review |
| `prefer` (default) | may review; the dispatcher picks another harness when one is available |
| `require` | may not (403) |

The user and the lead are independent of any author.

## Validation by delegation

The lead validates in the user's place only when all of these hold:

| Condition | Otherwise |
|---|---|
| the setting `delegation` is on | 403 |
| the lead is neither the assignee nor the approver | 403 |
| the card is in `review` and `approved` | 409 |
| the approval is the user's, or an agent's that satisfies `review.cross_harness` as it is now | 403 |
| the card is not frozen | 409 |
| no run is active on it | 409 |
| its branch has not moved since the approval | 409 |
| every sub-card is `done` or archived | 409 |

The validation is journaled as delegated. Only the user switches `delegation`. The user may validate a card
whose branch moved: the merge then takes exactly the commit that was validated.

## Freeze

A frozen card stays in its column with a reason (1 to 300 characters), who froze it, since when, and
optionally what thaws it: a list of cards, a request, or both. Nothing is launched on it; a run already going
is told, not killed. It thaws by hand (user, lead, or the agent on its own card), or by itself once every
card of the list is `done` and merged, and the request is answered or withdrawn. Freezing a card for
something that already happened is refused (409). Freezing a frozen card replaces its reason and triggers.

## Requests

A request is what somebody waits for from the user: a `decision` (2 to 5 options), a `trial` or a
`validation`. The user answers it, with the numbers of options counted from 0, a text, or both. Whoever asked
may withdraw it; a closed request takes no answer.

## How a run ends

A run ends in one of three ways, `succeeded`, `failed` or `stopped`, with one cause. The end moves the run
alone, never the card.

| End | Class | Causes |
|---|---|---|
| `succeeded` | `ok` | `delivered` (the card reached `review`, or a verdict was given), `asked` (the agent asked a request and stopped), `merged`, `nothing_to_merge` |
| `failed` | `harness_wide` | `harness_auth`, `harness_limit` |
| `failed` | `machine` | `harness_error`, `sandbox_unavailable`, `workspace`, `launch`, `timeout`, `main_moved`, `internal` |
| `failed` | `agent` | `no_delivery` (the session ended, the card neither moved nor asks), `rebase_conflict`, `verify_failed`, `dirty_worktree`, `sha_mismatch` |
| `stopped` | `operator` | `by_human` (a stop asked for), `recalled` (the card left the state the run was for) |
| `stopped` | `machine` | `server_shutdown` |

`harness_auth`, `harness_limit` and `server_shutdown` are not charged to the card.

What each end leaves behind, and what happens next:

| | `succeeded` | `failed` | `stopped` |
|---|---|---|---|
| The card | where the agent put it | where it was | where it was |
| The branch and the worktree | kept, cleaned only after the merge | kept, uncommitted files included | kept, uncommitted files included |
| The harness's session | its id stays on the run: the next run of the card resumes it | kept | kept |
| What was under way (a commit, a comment, a merge's check) | finished | not rolled back; a merge's check command is killed and the main branch is untouched unless the fast-forward had happened | as for `failed` |
| Next | nothing: the card's new state decides | `machine`: tried once more for this entry, resuming the session; `harness_wide`: the harness is suspended; `agent`: nothing starts and the lead is told, but a merge sends the card back to its author | `server_shutdown`: resumed at the next start; `by_human` and `recalled`: nothing until a relaunch or a new entry |

The fast-forward of the main branch is the only atomic point of a merge.

## Why a card starts, or does not

Every card has exactly one reason.

| Reason | The card |
|---|---|
| `will_launch` | starts at the next tick |
| `backlog` | waits in the backlog |
| `proposal` | was proposed by an agent and not yet accepted |
| `paused` | waits: dispatching is paused |
| `merged` | is merged |
| `nothing_to_merge` | is done and had nothing to merge |
| `frozen` | is frozen |
| `running` | has a run |
| `awaiting_answer` | waits for the answer to a request |
| `no_assignee` | has nobody to work on it |
| `assignee_acts` | is the user's or the lead's to work on |
| `role_unknown` | names a role that does not exist |
| `role_inactive` | names a role that is disabled |
| `no_reviewer` | has nobody to review it |
| `no_independent_reviewer` | has no reviewer of another harness, which is required |
| `reviewer_acts` | is the user's or the lead's to review |
| `harness_unavailable` | needs a harness that is not usable |
| `harness_suspended` | needs a harness that is suspended |
| `sandbox_unavailable` | needs a sandbox the machine does not give |
| `network_rule` | has a role with no network on a harness that needs it |
| `role_at_cap` | waits for an instance of its role |
| `board_at_cap` | waits for a slot of the board |
| `retry_scheduled` | is tried again after a failure of the machine |
| `already_ran` | had its run for this entry, which did not move it |
| `rework_cap_reached` | was sent back too many times: a human looks |
| `awaiting_validation` | is approved and waits to be validated |
| `merge_queued` | waits behind another merge of its project |
| `project_not_ready` | belongs to a project whose repository cannot be used |

## The dispatcher

Written by the card that builds the dispatcher.
