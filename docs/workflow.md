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
| Ask the user a gesture (a card assigned to them) | yes | yes | from its own card |
| Deliver a file | yes | yes | for its own card |
| Answer a request | yes | no | no |
| Say what was done with an answer (« applied ») | yes | yes | a request of its own card |
| Withdraw a request | yes | yes | one its run asked |
| Accept or dismiss a proposal | yes | yes | no |
| Archive a card | yes | a card that is not `done` | no |
| Change roles, settings; lift a harness's suspension; create a project, change its name, branch or check command, archive it | yes | no | no |
| Change a project's description, or its status between `scoping` and `active`; link projects, unlink them | yes | yes | no |
| Move a project's status to `done`, or out of it | yes | no | no |
| Save a version of a project's specification, restore one | yes | yes | no |
| Read a specification and its versions | yes | yes | yes |
| Read the state of the installation | yes | yes | no |
| Read the board: cards, comments, requests, runs, the journal | yes | yes | yes |
| Read what waits for the user, the logbook, a run's log, the lead's inbox | yes | yes | no |
| Use the notepad | yes | yes | no |
| Mark the mentions of the user read | yes | no | no |

## Projects

```text
scoping ⇄ active → done          archived: apart, and the only one that closes anything
```

A project is an app: a lane of the board over the cards of its repository. A **status** starts and stops
nothing — the dispatcher never reads it —; the board hides the lane of a `done` project with no open card.
A card has one project and never changes it.

- **Archive**: the user alone, refused (409, with the count) while a card of the project is open — a card
  that is not archived and not both `done` and merged. An archived project takes no new card (409), has no
  lane, keeps its cards and history readable; `unarchive` brings it back as it was. **Its repository stays
  its own**: registering it again is refused, naming the archived project and `wzdr project unarchive`.
- **A link** says `from` builds on `to`. Refused, in this order: the actor (403), an archived end (409), itself
  (400), the same link (409), a cycle (400), a seventeenth (400).
- **A slug no project has is 404 whoever asks**: the store reads the project, then asks the rule, which
  judges the actor. The two routes that read the disk — `POST /api/projects` and `POST /api/projects/{slug}/repos` —
  judge the actor first, so anybody else reads 403 whatever the path.
- **A repository is one project's.** `POST /api/projects` resolves the path before the store sees it —
  links followed, no `..`, no trailing separator — and the table's `UNIQUE` refuses a second project on
  the same text; the refusal names the first project. What the resolution does not catch: one disk
  mounted at two places, and a project registered before this rule through a link (its text stays as it
  was sent). A project made straight in the store is not resolved.
- An archived project refuses a new card before the card's own rules are read (409).
- **Which project a command means** when it names none: the one of the agent's card, else the one a
  repository of which — its own or one more, the innermost — holds the current folder, else the only one that
  is not archived. In the folder of an archived project the command is refused and the sentence says how to
  bring the project back or name one: it never falls to another project.

## Several repositories

For an app made of several services a project holds **repositories more** beside its own — `wzdr project repo
add` (`docs/cli.md`). The project's own repository, its branch and its check command stay where they were: a
project of one repository reads and writes as before.

- **Who**: adding one, changing its branch or check command, removing it are the user's alone — it is a path of
  the machine, as a project's is. Refused, in this order: the actor (403 — for the route, before the disk is
  read), an unknown project (404), an archived one (409), a name that is not a-z, 0-9 and `-` or is over 40
  characters (400), a name the project uses (409), a seventeenth (400), a path that is already a repository
  of any project, own or more, archived or not (409, naming the holder). A name and a path never change: a
  card's branch is in that path. A removal is 409, with the count, while a card of any state names the
  repository.
- **A card is one repository's.** Its branch, its worktree, its review's tree, its merge and the check
  command run before the merge are that repository's; the engine opens it by `Ctx::project_of(&card)`.
  Which repository a new card gets: the one named (`--repo`, `repo` of the route's body); else its parent's;
  else the project's own — or, from the command line, the repository more that holds the current folder,
  which is where an agent's worktree is (a parent's repository wins over the folder's). A name the project
  does not have is a 400 that lists the ones it has.
- **A card changes repository only before it has run**: the user or the lead, once no run of any kind
  — work, review or merge, ended or not — exists for it; after that 409, and the answer is a card in the
  other repository.
- **A change across two repositories is two cards** — sub-cards of one parent, one frozen on the other when
  their order matters; nothing merges two repositories as one act. A sub-card may be on another repository
  than its parent's.
- **How validated cards reach the main branch** is the project's `merge_mode`, the user's choice alone (the
  lead and an agent read 403): `local`, the default, merges here; `pull_request` pushes a branch and opens a
  pull request ([below](#a-merge-by-pull-request)). It cannot be switched (409) while a card of the project
  waits for its pull request; a card that waits for a merge follows the new mode.
- **One merge at a time a project**, whatever the repositories: the second card waits (`merge_queued`), then
  both land, each in its own repository's branch.
- **The deliverables, the work folders and the specification are the project's**, one set. The lead starts in
  the project's own repository.
- A repository more whose folder is gone holds **its cards** with the reason, naming the path; the project's
  other cards go on.

## The specification

One Markdown text a project, every version kept whole (`project_specs`). A version is a number from 1, the
text, a note (one line), its author (`user` or `lead`) and its instant. A project with none reads as version
0, empty, so that a first save names `base_version` 0 like any other.

- **Saving** is the user's or the lead's, on a project that is not archived. Refused, in this order: the
  actor (403), an archived project (409), **a base that is not the current version (409: « the specification
  changed since version B (it is at version C): read it again, carry your edit over, save again »)**, a text
  over 200 000 characters (400), a note of several lines or over 300 characters (400). Two writers who read
  the same version cannot overwrite each other: the second reads the 409.
- The text is trimmed at its end. **A text equal to the current one writes nothing**: no version, no event,
  the current version is answered.
- **Restoring** version N is saving its text on the current version with the note « restores version N »: a
  new version on top, through the same rule.
- **An agent reads it, never writes it.** At a run's start the engine writes the current text as `spec.md` in
  the run's context folder and the first message names it under « Context »; a project with no version has
  neither. A run started after a new version finds the new one. What changed between two versions is
  computed by the page, not the server.
- The journal's `project.spec_revised` holds the slug, the version and the note — never the text.

## The installation

`setup::state` reads six steps, in this order, from facts the engine gathers — the sandbox's self-test, whether
`git` runs, each harness's own status command, the roles, the projects. Nothing is stored: an installation is
complete because it is, and a login that expires makes `agents` undone again. A harness's status is asked at
most once a minute (the engine keeps a probe sixty seconds): the state follows a login that went away within
that minute, and at once after a start of the server.

| Step | Done when |
|---|---|
| `sandbox` | the self-test passes, or no active role asks for a sandbox |
| `git` | `git` runs |
| `lead` | the harness of `[lead] harness` is installed (its own login is the user's) |
| `agents` | at least one harness is available for the tool's agents (installed, recent enough, logged in) |
| `roles` | every active role names an available harness |
| `project` | a project that is not archived exists |

`GET /api/setup` is the user's and the lead's; **the actor is judged before the engine is asked**, because
reading it runs each harness's status command. `wzdr setup --status` prints it and exits 1 while it is not
complete. While the step `lead` or `project` is not done, the lead's tab (`GET /api/lead/spec`) answers
`assistant: true`: the command `wzdr setup`, in the user's home, with the board's address and no token.

**The assistant** (`wzdr setup`, without `--status`) is a conversation that does what each undone step says,
in order, through the routes of the commands it names and with the user's token — so every change is the
user's in the journal, and no rule of the board changes for it. It reads the state again before each step.

- **A server first.** On a new home there is neither a server nor a token. When no address is given
  (`--url`, `WZDR_URL`) and none answers, an assistant that will ask — an input that is a terminal, a pipe or
  a file, or `--yes` — starts one by `wzdr serve --detach`'s own function and prints its line. A reading
  (`--status`, or no input and no `--yes`) starts none; nor does an address given.
- **A sandbox that does not run** stops it at that step, when an active role asks for one: it says the cause
  and the gesture that repairs it (the package, the kernel setting; `sandbox-exec` on macOS), asks nothing
  and exits 1 — run again, it takes up there, the server looking for the sandbox anew. It proposes no
  toolchain mount while the sandbox fails, even when no role asks for one.
- **The lead's harness** is written to `[lead] harness` of `config.toml` with the private-file writer of
  `serve`. A server reads that file at its start: the assistant stops it and starts it again **on the port it
  had**, and the step's proof is read from the new one — never while a run is active (it prints
  `wzdr stop` and `wzdr serve --detach` for later, and the step stays as the running server sees it).
- **A login** is the adapter's own, in the foreground; the assistant never sees what is typed there. `--yes`
  runs one only for the harnesses `--agents` names.
- **The roles**: each active role without an available harness is proposed one — work on the lead's harness,
  review on **another** when there is one, and then `review.cross_harness = require`. A no leaves the role
  and the setting as they were.
- Run on a complete installation it says so, asks nothing and writes no event.

## What a session is told

`wzdr skills` lists the skills installed under `<home>/skills` — name, duty, when it is read, size, `edited`
when the text is not the one this version offers, `newer text beside it` when a `SKILL.md.new` waits — and
says, last, when a skill passes `MAX_SKILL_BYTES` (8 000) or the `always` skills of a duty pass
`MAX_ALWAYS_BYTES` (12 000): a test holds both for the embedded set, and for a skill of the user's own the run
is told anyway. `wzdr skills --role <name>` prints the lines that run of the role finds under « Skills » in
its first message: `skills::for_role` chooses them (the skills of the role's duty, all of them when it names
none) and `prompt::skills_section` writes them, the same two functions a run uses.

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
| out of `done` | the validation, the verdict and the merge (`merged_sha`, `merged_at`) are cleared: validated again, the card is merged again. The journal keeps `card.merged`. The address of a pull request is taken off the card; when it was not merged, a comment says it is still open on the forge |
| to the card's own column | only its position changes |

A « changes » verdict, a relaunch, the answer to the request a card is frozen on, and the gesture it waits for done, give a new entry too.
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

## A handover is of a clean worktree

An agent's move of its card from `in_progress` to `review` is refused (409) while its worktree holds anything
`git status --porcelain` names: the refusal lists the files (20 of them, then how many more) and the three
ways out — commit, delete, ignore. The run is still there to take one; left to the merge, the same file costs
a validation, a new run and a new review with no code changed. `git` is asked in a sandbox, as the merge asks
it — from a git folder made beside the run for the question (copies of the card's `HEAD` and index), never
through the `.git` and `commondir` links an agent can rewrite, and never writing under the live worktree —,
and given 30 s; when it cannot be asked (no sandbox on the machine, a `git status` that fails) the move
passes and the server logs why, for the merge asks again (`dirty_worktree`). The user's and the lead's moves
are not held to it. A review run has a worktree of its own, thrown away at its end, and sees the author's
read-only: what a reviewer leaves cannot make a card dirty.

## Validation by delegation

The lead validates in the user's place only when all of these hold:

| Condition | Otherwise | Decided by |
|---|---|---|
| the setting `delegation` is on | 403 | `rules::lead_may_validate` |
| the lead is neither the assignee nor the approver | 403 | `rules::lead_may_validate` |
| the card is in `review` and `approved` | 409 | `rules::lead_may_validate` |
| the approval is the user's, or an agent's that satisfies `review.cross_harness` as it is now | 403 | `rules::lead_may_validate` |
| the card is not frozen | 409 | the move (`check_delegation`) |
| no run is active on it | 409 | the move (`check_delegation`) |
| its branch has not moved since the approval | 409 | the move (`check_delegation`) alone |
| every sub-card is `done` or archived | 409 | the move: it holds the user as well |

**One rule, and every reader of it.** The first four conditions are one function of the card and the
settings, `rules::lead_may_validate`; the refusal of the move calls it first, in this order, and keeps the
three of the moment. Nobody else reads the setting to say who validates: the reason of a card
(`wzdr why`, `GET /api/cards/{id}/why`) is `awaiting_validation`, and its `delegation` says whether the lead
may validate **this card** — not only whether the setting is on —; the home page lists a card whose
`delegation` is false as the user's and counts it; the lead's notice « approved: validate it » is told only
for a card the rule accepts; the card's panel offers the lead « Validate » and the move to `done` only when
the reason says so, and nothing while it loads. The reason does not see the branch's tip (the seventh
condition: git's to say): a card approved on a commit its branch has since left stays the lead's, and its
move is refused with « needs its review again » — having it reviewed again is the lead's work, and the user
may validate it meanwhile.

The validation is journaled as delegated. Only the user switches `delegation`. The user may validate a card
whose branch moved: the merge then takes exactly the commit that was validated.

## Freeze

A frozen card stays in its column with a reason (1 to 300 characters), who froze it, since when, and
optionally what thaws it: a list of cards, a request, or both. Nothing is launched on it; a run already going
is told, not killed — « The card was frozen by <who>: <reason>. Commit what is sound and end your turn. », on
its input or, for a harness told through a file, in its run's inbox. **What a frozen run becomes**: when the session ends its turn, or its process
leaves, with nothing handed over and the card still frozen, it is not nudged and its run ends `stopped` /
`frozen` — not a failure, not counted, the lead is told nothing of that end; its commits and its worktree stay.
The thaw gives the card a new run, which resumes the session. A session that goes on working under a freeze
is not stopped by it — a freeze orders work, it does not take it back —: what it hands over ends `delivered`.
A turn the harness reports as failed ends by the harness's own cause, frozen or not. (A freeze the agent
asked itself, with a request or a gesture, ends its run `asked` and brings it back at the answer.) It thaws by hand (user, lead, or the agent on its own card), or by itself once every
card of the list is `done` and merged (a gesture: `done` is enough, « Gestures »), and the request is answered
or withdrawn. Freezing a card for something that already happened is refused (409). Freezing a frozen card
replaces its reason and triggers. A request or a gesture asked with a freeze from a card that is already
frozen on a trigger **joins** it instead: the card waits for the cards of both and for the request, thaws
once every fact has happened, and the answer gives it its new entry. Two requests asked with a freeze keep
the last one (a freeze holds one request); a freeze that waits for a hand has no trigger to join and is
replaced. The reasons are joined with `; ` (300 characters at most).
Reopening a merged card freezes nothing again: what its merge thawed stays thawed, and a freeze set after the
reopening waits for the next merge. A card reopened while it was being merged is not marked merged by that
run: `card.merged` is journaled, and what waits for the card waits for its next merge.

## Requests

A request is what somebody waits for from the user: a `decision` (2 to 5 options, exactly one recommended), a
`trial` (steps to follow) or a `validation` (something to look at). It is a question of one line and a form
(`RequestForm`): the context in Markdown, the options with what each implies, why one is recommended, the steps
and the criteria, the fields the user fills, links. Every part but the question may be left out; a form is
checked when the request is asked, and refused once with all its problems (400).

The user alone answers it, with a `choice` — the id of an option or `none` for a decision, `passed` or
`failed` for a trial, `approved` or `changes` for a validation —, the values of its fields keyed by field id,
and words. A missing `choice` is refused: words alone do not answer a choice. `none`, `failed` and `changes`
need words, a required field needs a value unless the choice is `none`, and an id the form does not have is a
400. A closed request takes no answer.

Whoever asked may withdraw it. A card frozen on a request thaws **at the answer** (the user's word of
12/12/2026), with a new entry: its agent is launched again and told the answer. **Somebody then says what was
done with it** (`wzdr request applied`): the user, the lead, or an agent of the request's card. Until then
the answer is « to apply »; the mark is a trace and a reminder, and moves no card. An answer asked on a card
worked by a role is the role's own session to apply — the answer carries `agent_applies` true, and a page
offers the marking only when no agent is the one to do it.

A request an agent asked outlives the run that asked it, whatever that run's end: it stays open and its freeze
stays, until somebody answers or withdraws it.

## Mentions

A comment may name `@user` or `@lead`; nothing else is a mention (a role, an instance's label, an unknown
word are text). The parser (`mentions::parse`, a pure function) is applied wherever a person or an agent
writes a comment — a comment, and the comment of a verdict; the system's comments (a return by the merge
queue) are not parsed. It reads line by line and ignores the lines of a fenced block (three backticks or
tildes; an unclosed one runs to the end), a line indented by four spaces or a tab, a line whose first
character after spaces is `>`, and what stands between two backticks. In what is left `@name` counts when the
`@` opens the line or follows a character that is none of letters, digits, `_`, `.`, `-` and `@` (so
`me@lead.example` names nobody), the name is exactly `user` or `lead` in lower case, and what follows is the
end or a character that is none of letters, digits, `_` and `-` (so `@leader` and `@lead-2` name nobody,
`@lead.` does). Each name counts once, and **the author is never named by their own comment**.

`@user` writes a row the user reads (it waits on the home page until the user opens the card or reads them
all); `@lead` is a notice of the lead's digest, which wakes its watch. The journal's event holds the names
(`mentions`), never more of the comment.

## The home page

What waits for the user is one projection of the board as the dispatcher sees it (`home::awaiting`; the page
and `wzdr awaiting` print the same): the open requests on a card that is not archived; the cards to validate
(the reason `awaiting_validation`); the cards the user reviews; the gestures and the cards the user took; the
cards whose entry had its run and it was stopped (`already_ran` with a cause of the operator's, `by_human`
or `recalled`): nothing starts on its own again, the tile says so, and someone has to relaunch them; the
unread mentions. A card is in one list at most — to validate before to review before gestures — and a
frozen card, whose reason is `frozen`, is in none. The number the page and the navigation show counts the
requests, the cards to validate, the cards to review, the gestures, the cards waiting to be relaunched, and
the cards with an unread mention.
A card the lead may validate (`delegation` true in the reason) waits for the lead **while a lead session is
present** — listed apart, not counted; without one, nobody else will validate it: it is the user's, counted,
and the page offers its validation on the spot. `Home.lead_present` says which it is. The sessions are the
active runs (work, then reviews, then merges, oldest
first). The answers given are those not applied yet, then those applied in the last 7 days, 10 at most, each
saying whether an agent is the one that will apply it.

On the page, a request offers « Answer » to the user; a validation asked from the home page is followed there
(validation under way, merge in progress, merged, sent back with its cause, or refused), in a live region that
links to the card; a board that holds no card offers to create the first one, and a block that holds nothing
draws no frame.

The logbook (`GET /api/logbook?hours=12|24|72`) is the runs that overlap the window and the marks of the five
events that deserve one (a request asked or answered, a card validated, merged or returned); beyond 2 000 of
either the oldest are dropped and the reply says so. The user's notepad is `wzdr note` and `/api/notes`: the
user and the lead read and write it, an agent's token is refused; a note becomes a card of the backlog or is
discarded, and a closed note is refused (409).

The lead's inbox also lists the answers still to apply: one reminder line each after every digest the lead
receives — `wzdr inbox`, `wzdr wait`, and the one its stop hook hands over when it comes back —, until
somebody says what was done (`wzdr request applied`). They are not notices: acknowledging the inbox does not
silence them, and they never wake the lead by themselves.

## Gestures

A gesture is what only a human can do: install a library, log a harness in, plug a device. It is a **card**,
assigned to `user` and put in `todo`, with `gesture_for` naming the card that asked — it is done or not,
may take a day, and another card can wait for it. The user, the lead, or an agent **from its own card** asks one
(`wzdr gesture`); this is the one case where an agent creates a card that is not a proposal, and its rule
(`rules::check_gesture`) is narrow. A gesture is **not a sub-card** of its asker: an open sub-card holds its
parent's validation, and a gesture meant for after the merge would hold the merge it waits for.

With `--freeze` the asking card waits for it (`until_cards`, the reason is the title). A gesture is met the
moment the user moves it to `done`: it has nothing to merge, and no merge runs on a machine without a sandbox,
so the freeze lifts in the call that validates it. The lead cannot close it (it was never approved in review).
The card and the freeze stay whatever the end of the run that asked. The user's own cards, gestures
included, are `wzdr board --mine` (`GET /api/cards?holder=user`).

A run that ends its turn on a gesture its card waits for ends `asked`, as it does on an open request: the board
reads « the run left something the user must do » in the journal (the gesture's creation by that run), not only in
the open requests. And the thaw of a gesture gives the asking card a new entry, as an answer does: the user's
move to `done` thaws the card and asks for a run again, which resumes the session and is told « The gesture
« … » is done. » (`wzdr card relaunch` is for the rest). A gesture asked without a freeze changes none of this:
the card was never held and the run's end is its own.

## How a run ends

A run ends in one of three ways, `succeeded`, `failed` or `stopped`, with one cause. The end moves the run
alone, never the card.

| End | Class | Causes |
|---|---|---|
| `succeeded` | `ok` | `delivered` (the card reached `review`, or a verdict was given), `asked` (the agent asked a request, or a frozen gesture, and stopped), `merged`, `nothing_to_merge`, `pull_request_opened` |
| `failed` | `harness_wide` | `harness_auth`, `harness_limit` |
| `failed` | `machine` | `harness_error`, `sandbox_unavailable`, `workspace`, `launch`, `timeout`, `main_moved`, `internal` |
| `failed` | `agent` | `no_delivery` (the session ended, the card neither moved nor asks), `blocked` (a tool the session needed was refused; the run's note names it), `rebase_conflict`, `verify_failed`, `dirty_worktree`, `sha_mismatch`, `pull_request_closed` |
| `stopped` | `operator` | `by_human` (a stop asked for), `recalled` (the card left the state the run was for) |
| `stopped` | `machine` | `server_shutdown`, `frozen` (the card was frozen under its agent), `forge_unavailable` (a pull request could not be opened) |

`harness_auth`, `harness_limit`, `server_shutdown`, `frozen` and `forge_unavailable` are not charged to the card.

What each end leaves behind, and what happens next:

| | `succeeded` | `failed` | `stopped` |
|---|---|---|---|
| The card | where the agent put it | where it was | where it was |
| The branch and the worktree | kept, cleaned only after the merge | kept, uncommitted files included | kept, uncommitted files included |
| The harness's session | its id stays on the run: the next run of the card resumes it | kept | kept |
| What was under way (a commit, a comment, a merge's check) | finished | not rolled back; a merge's check command is killed and the main branch is untouched unless the fast-forward had happened | as for `failed` |
| Next | nothing: the card's new state decides | `machine`: tried once more for this entry, resuming the session; `harness_wide`: the harness is suspended; `agent`: nothing starts and the lead is told, but a merge sends the card back to its author | `server_shutdown`: resumed at the next start; `frozen`: resumed once the card is thawed; `forge_unavailable`: tried again after five minutes; `by_human` and `recalled`: nothing until a relaunch or a new entry |

The fast-forward of the main branch is the only atomic point of a merge.

### A run that handed over

A run that handed over — the card in `review`, the verdict given, a request or a gesture asked — ends when its
session's turn or its process does. A process that stays, on a command that never returns, has five minutes
(`HANDOVER_GRACE_MS`) from the moment the board shows the hand-over: its process group is then stopped and the
run ends `succeeded` with that cause, `delivered` or `asked`. What comes next, a review for one, starts then.

**A question is a hand-over even without a freeze.** An agent that asks with no `--freeze` and goes on working has
those five minutes and no more, an answer in the meantime included: its run then ends `asked`, its commits and its
worktree stay, and once the request is answered the card waits for `wzdr card relaunch`. An agent that must go on
asks nothing, or freezes its card and is brought back at the answer.

### A message to a run

`wzdr run message` (and `POST /api/runs/{id}/messages`) keeps the words as a comment on the card, then hands them to
the run's session, and says **what became of them** in one of three words:

| `delivery` | When | The command says |
|---|---|---|
| `written` | the session is told on its input, and the line was written and acknowledged in time | « written to the session » |
| `queued` | the line is in the run's inbox (a harness told through a file), or its write on the input of a session that does not read is begun and not finished | « queued: the session has not taken it yet » |
| `none` | no live session, a merge, a harness with no transport, a write that failed, a run that is over, or a line not begun in time on the input, which is then never written | « not delivered: kept as a comment » |

`delivered`, in the answer and in the `run.message` event, is true for `written` alone: a `queued` line is in the
inbox, which is not the session having read it. What the engine cannot know — that a queued line *was* taken — it does
not say: the inbox emptied is the proof, and the run's end with no later `run.message` for it is its trace. A line
still in the inbox when the run ends is journaled at that end as not delivered.

A session told on its input has five seconds (`WRITE_WAIT`) to make room for a line. Past them, a line whose write
is not begun is taken back and never written: « not delivered » stays true, and sending it again cannot make it
arrive twice. A write already begun cannot be taken back without cutting the line in two: it is answered `queued`
and finishes when the session reads. Should the run end first, the line is lost, and nothing later in the journal
says so.

### What a merge removes

After a merge, and at every start, the card's worktree, its store and its branch are removed. One rule comes
first: **nothing is removed that was not seen committed and taken by the merge**. The worktree was clean when
the merge started, but the project's check takes a while and somebody may write there meanwhile; so just
before the removal `git status` is asked again, in a sandbox, and the branch must hold no commit but those
that were merged. Otherwise the card stays merged, its worktree, branch and store stay, a comment on the card
says so and the lead is told (once). The same holds for the clean-up that a start finishes. Once what is to
be kept is taken out, nothing there is uncommitted and the branch has no commit of its own, the next merge or
start removes them. Files that git ignores are not looked at.

An **archived** card's worktree and store go by the same rule, and its branch always stays. The clean-up runs
when the card is archived (the engine reads the `card.archived` event), at every merge and at every start. When
the worktree may not go — it holds uncommitted work, or git could not say that it holds none (the card has no
run to look from, or no sandbox can run git) — a comment of the system on the card says where it is, the journal
gets `card.worktree_kept` with `archived: true`, and the lead is told; once for each archiving.

**A removal that fails** — the repository's objects in the card's store cannot be packed, or a file cannot be
deleted — removes nothing that holds commits. A comment of the system on the card gives the error, the journal
gets `card.cleanup_failed` and the lead is told, once for the merge or the archiving; every merge and every
start tries again.

### A merge that fails

A cause that is the branch's returns the card to its author: back to `in_progress`, validation and review
cleared, one more rework round, a comment that says the cause's sentence once then the facts in a code block (whatever they hold, none of it is read as Markdown) (the
files of a conflict, the command, its exit code and the last 40 lines of the check's output). The run keeps
the check's facts as data in its `verify` field, and the page says them in its own language. A cause that
is the machine's leaves the card `done` and the merge is tried again by itself. Neither moves the main
branch.

| Cause | Why | The card | The merge |
|---|---|---|---|
| `dirty_worktree` | the author's worktree has uncommitted changes, even with nothing committed: it is kept | returned | after the card is validated again |
| `sha_mismatch` | the branch is not at the validated commit | returned | after the card is validated again |
| `rebase_conflict` | the branch conflicts with the main branch | returned | after the card is validated again |
| `verify_failed` | the project's check command failed | returned | after the card is validated again |
| `timeout` | the check passed `merge.verify_max_secs` | stays `done` | tried once more |
| `main_moved` | the main branch moved twice during the check | stays `done` | tried once more |
| `workspace` | the repository cannot be used as it is: an uncommitted change of yours in a file the card touches, a `git status` that fails | stays `done` | tried once more |
| `sandbox_unavailable` | the machine has no sandbox | stays `done` | waits until there is one |
| `internal` | anything else of the tool's | stays `done` | tried once more |
| `server_shutdown` | the server stopped | stays `done` | replayed from the first step at the next start |
| `by_human` · `recalled` | a stop asked for; the card reopened during the check | stays where it is | nothing until a relaunch or a new entry |
| `forge_unavailable` | by pull request only: see below | stays `done` | tried again after five minutes, as often as it takes |
| `pull_request_closed` | by pull request only: it was closed on the forge without a merge | returned | after the card is validated again |

A machine's cause that comes back at the second try holds the card: `already_ran`, until a relaunch.

### A merge by pull request

For a project of `merge_mode` `pull_request`. The forge is reached with two things only: git, on the remote
`origin`, and the forge's program — `gh` 2.45.0 or newer, the one `[forge] program` of `config.toml` names,
else the one on the `PATH` —, with your own login. The tool holds no credential of a forge.

**Opening it** is the merge run, in this order:

1. the program, the remote `origin`, and a local main branch that holds nothing `origin` lacks;
2. the main branch follows `origin` (fetch, then fast-forward only);
3. the first steps of a local merge, unchanged: clean worktree, validated commit, rebase, the project's check;
4. the rebased commit is pushed to `card/<id>-<the first eight of its sha>`, never forced;
5. `gh pr create` on the address of `origin`, with the card's title and description.

The run ends `pull_request_opened`. The card stays `done` and not merged, keeps its worktree and branch, and
carries the address (`pull_request`); the project's next merge may start. A card with nothing ahead of the
main branch ends `nothing_to_merge`, as a local one does, and nothing is pushed.

**What holds it** costs the card nothing. Known without the network — no remote `origin`, no program or one
too old, a main branch ahead of `origin` as of the last fetch or push —, no run starts and the card says
`project_not_ready` with what is missing. Found by the run — the fetch, the push or the program that fails,
files of yours in the way, commits of the main branch that `origin` lacks —, the run ends
`forge_unavailable` and is tried again after five minutes; meanwhile the card says `project_not_ready` with
the error's first line. A push the forge **refuses** (a protected branch, a hook) is not the forge being away:
the run ends `workspace`, and a second refusal holds the card until a relaunch.

**Trying again** finds the same commit: the rebase takes its committer date from the validated commit, so
two tries on the same main branch push one branch, and a pull request that was opened before the tool could
record it (a crash, a lost answer) is found again (« already exists ») and kept. Two cases leave something
behind, which you may delete on the forge:

- the main branch moved between two tries: the commit changes, so does the branch's name, and the branch of
  the earlier try stays — if its pull request had been opened, a second one is opened beside it;
- your git signs commits with a key whose signatures carry the time (GPG): each try makes a new commit.

A card reopened while its pull request was being opened does not take it: a comment gives the address, and
says it can still be merged.

**Following it.** Every five minutes each waiting pull request is read (`gh pr view`), ten seconds each; a
round stops at the first that does not answer. The card says `awaiting_pull_request` with the address, and
what is in the way when something is: a conflict with the main branch, a forge silent for three reads.

| The forge says | Then |
|---|---|
| open | the card waits |
| merged | the main branch follows `origin`; once it holds the merge's commit, the card is merged as that commit and cleaned as after a local merge. Files of yours in the way, or a merge into another branch, are said on the card, which waits |
| closed without a merge | the card returns to its author: `pull_request_closed`, one more rework round |

Reopening a card that waits takes the address off it; the pull request stays open on the forge.

## The operations

The pages of the settings that look at the board's health — the harnesses, the incidents, the consumption, the
performance, the diagnostic — and the time line are **computed when they are read**. Each is one function of the
state at that moment (`wzdr_core::ops`) over what the store and the engine see; nothing is acknowledged, dismissed or
cached, and reading one writes nothing. The only thing kept for them is the last reading of a quota window, because a
window cannot be computed again. Only the user and the lead read them (`docs/api.md`, `wzdr ops`, `wzdr events`).

What a page says it does not know, it says: a cost a harness did not give is « unknown », never 0; a sum that mixes
known and unknown says how many runs gave none; a read cut at its cap says so (`truncated`). An incident is open
while its cause holds — a card waiting for somebody after a run that failed, a card sent back as often as it may be, a
project whose repository does not open, a harness an active role needs that is not available, a harness held by a
limit or another loss, a sandbox that fails — and goes when it is mended; a run a person, a freeze or the server
stopped is not one.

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
| `awaiting_pull_request` | waits for its pull request to be merged |
| `project_not_ready` | belongs to a project whose repository cannot be used, or cannot open a [pull request](#a-merge-by-pull-request) now |

## The dispatcher

One pure function, `dispatch::plan` (`crates/wzdr-core/src/dispatch.rs`), decides at each tick which cards
start, and gives every card its reason. The claim checks the rules again: the plan proposes, the claim
disposes. A tick comes at every event of the board (half a second after the first of a burst), when the
retry of a machine failure falls due, and every 30 s.

### When a card asks for a run

A card asks for a run when it has no active run, is not frozen and not archived, and the runs of its current
entry leave room for one.

| Column | Run | Who runs it |
|---|---|---|
| `todo`, `in_progress` | work | the assignee, an active role of duty work; none after the third « changes » |
| `review`, not yet approved | review | the card's reviewer, else the role picked for it |
| `done`, not yet merged | merge | no role. Also when the branch has nothing ahead: the merge's first step records it. None while its pull request is open |

A card that names no reviewer gets the first active review role by name that `review.cross_harness` allows:
`off`, any; `prefer`, one of another harness than the author's if its harness is available, else any
available; `require`, only one of another harness. A reviewer the card names is refused by the same rule
under `require`.

### Retries

For the runs of this kind in the current entry, from the last one:

| The last one ended | Then |
|---|---|
| `succeeded` | nothing; if its cause is `asked` and the request is still open, the card waits for the answer |
| `failed`, `machine` | once more, 30 s after the end; a second failure of the machine in the entry: nothing |
| `failed`, `harness_wide` | again, not counted: the suspension below holds it |
| `failed`, `agent` | nothing |
| `stopped`, `server_shutdown`, `frozen` or `forge_unavailable` | again, not counted (a card still frozen starts nothing; after `forge_unavailable`, five minutes later) |
| `stopped`, `by_human` or `recalled` | nothing until a relaunch or a new entry |

A new run resumes the session of the card's last ended run of the same kind, role and harness.

### Suspension of a harness

Derived from the harness's ended runs, never stored. A loss is a run ended `harness_auth`, `harness_limit` or
`harness_error`. A loss is lifted by any other run that **started** after it ended, or by the user; a
`stopped` run counts for nothing. The harness is held when the newest loss left is `harness_auth` or
`harness_limit`, or when the three newest are `harness_error`.

While held, one trial run at a time starts, 600 s after the last loss, the delay doubling at each further loss
up to 3 600 s; or 60 s after the provider's reset instant, when that instant was still to come at the loss. The
trial goes to a card that lost its last run to the outage, else to the first in order, among those no other
gate holds. It starts at the first tick after its instant — the next event of the board, or up to 30 s
later: nothing wakes the dispatcher at the instant itself. Merges are never held.

### Gates

A card that asks is held by the first of these that applies, in this order:

| Gate | Reason | Merges |
|---|---|---|
| dispatching is paused | `paused` | held |
| the project's repository cannot be used; for a card that is to open a pull request, its forge cannot | `project_not_ready` | held |
| the harness is not available | `harness_unavailable` | no harness |
| the harness is suspended, and this card has no trial | `harness_suspended` | no harness |
| the sandbox is unavailable while the role enforces it, and for a merge always | `sandbox_unavailable` | held |
| the role has no network and its harness needs one | `network_rule` | no role |
| the role runs `max_instances` runs | `role_at_cap` | no role |
| the board runs `dispatcher.max_runs` work and review runs | `board_at_cap` | outside the cap |
| another merge runs, or starts, in the project | `merge_queued` | one at a time |

### Order

Candidates are served merges first, then reviews, then work runs that resume or retry, then new work runs;
within each, by priority (`urgent` first), position and id. A held card keeps its place and takes no slot. A
launch takes the lowest free instance of its role.
