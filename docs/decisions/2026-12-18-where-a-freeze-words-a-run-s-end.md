# A freeze words the end of a run only where nothing else is to be said of it

**Context.** A run whose card was frozen under it ends `frozen`, with no nudge (plan of I4, §9.1). The plan
places the rule after the hand-over and the recall and before the nudge, and leaves two cases open.

**Choice.**
- **A turn the harness reports as failed keeps the harness's cause**, frozen or not. No nudge was due
  there, and `harness_auth` and `harness_limit` hold for every card: worded `frozen`, the loss would not
  suspend the harness. The same for a process that leaves on an error or a crash.
- **A process that is gone is told nothing**: for it the rule reads the card alone. Writing the freeze to
  the inbox of a session that left would journal a message « not delivered » that nobody was waiting for.

**Why not « told, or nothing ».** A card frozen as its session ends would then be nudged, or its session
resumed, to be told of the freeze: the race the plan asks not to depend on.
