# Readings the engine makes where the plan is silent

**Context.** §8 to §12 of the plan leave a few cases open that the engine has to answer.

**Decisions.**

- **One run may have two processes.** A harness that leaves by itself after its turn, with nothing handed
  over, cannot be nudged on its input: the run resumes its session in a second process whose first message
  is the nudge, once. A harness that cannot resume ends `no_delivery`. The run's usage is the sum of its
  processes' last counts (test 9 reads « a run resumed after a retry » this way). A run the dispatcher
  starts again is another run, with its own count: nothing is counted twice.
- **A role that names no skill is given every skill of its duty** (and the `any` ones). The built-in roles
  are seeded with an empty list; read as « none », their sessions would be named no skill at all.
- **`skills.synced` is journaled when a skill was replaced or kept**, as the journal's table (§6.3) says.
  The lead is told of the kept ones only.
- **`server.recovered` is journaled at every start**, with an empty list when the last stop was a clean one.
- **A recall.** A review run is recalled when its card left `review` with no verdict; a work run when its
  card went to `backlog` or `done` without this run having handed it over. A work card somebody else moved
  to `review` counts as handed over.
- **A card's `work/` folder is made for every run**, with a sandbox or without one.
- **The sandbox shows an `objects/info` folder of the run's own** over the repository's: its alternates file
  keeps this card's store and drops the other cards', which are not mounted and of which git would complain at
  each command. A folder and not the file: the host replaces the file by a rename, which would take a mount
  put on the file itself away. What else the repository keeps in `objects/info` (a commit-graph) is not seen
  from inside, which costs speed only.
- **A process is started from a thread of its own**, which lives as long as it: bubblewrap's
  `--die-with-parent` follows the thread that started it.
- **A run's process is known after a crash by its id and its start time**, written in `<home>/runs/<run>/pid`.
- **Two seams for the tests**, hidden from the documentation: `EngineHandle::set_recall_grace_ms`, since
  the five minutes of `RECALL_GRACE_MS` have no field in `EngineConfig`, and `EngineHandle::claim_all`,
  the claiming half of a tick, for a claim refused between the plan and the claim.

**Not settled here.** The inbox file of `Steer::InboxFile` is written, but not mounted in the sandbox: the
two harnesses that use it come in I3.
