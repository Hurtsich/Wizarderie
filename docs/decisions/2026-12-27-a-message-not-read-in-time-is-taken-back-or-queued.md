# A message not read in time is taken back, or said to be queued

**Context.** A message to a session told on its input is written by a thread of its own, and the sender waits five
seconds for it. Past them the answer was « not delivered » while the bytes stayed with that thread and could reach
the session later: whoever sent the message again could have it arrive twice.

**Choice.** The answer must stay true afterwards. The writer and the sender who stops waiting claim the message,
and the first claim wins:
- **not begun**: the sender takes it back, it is never written, the answer is `none`;
- **begun**: the answer is `queued`. The write finishes when the session reads.

**Why not the alternatives.** Saying `written` as soon as the line is with the thread claims what may never happen.
Taking back a write already begun would leave half a line on the input and spoil every line after it. A fourth word
for this case would change the contract of the API for what `queued` already says: not yet known taken.

**Limit.** A queued line of an input is lost if the run ends before the session reads it, and the journal does not
say so afterwards, as it does for a line left in an inbox.
