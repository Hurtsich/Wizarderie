# What the store decides where the plan is silent

- **One event per mutation.** A mutation that also moves the card or writes a comment journals only what was
  done (`card.validated`, `card.reviewed`, `card.returned`), so that the lead's digest and the page never read
  one gesture twice. What it does to something else has its own event; the list is in
  [`data-model.md`](../data-model.md).
- **No `project.archived`.** The plan lists the kind, and no method of the store archives a project.
- **A merge run has no token.** `Claimed::token` is empty and no row is written: no agent holds it.
- **Three refusals live in the store**, not in `rules.rs`, which has no function for them: a project's slug
  (it names a folder under the tool's home), answering or withdrawing a request of an archived card, and a
  claim whose instance is outside the role's cap.
- **`ask` with `freeze`** replaces the card's freeze, as any freeze does: its reason is the first 300
  characters of the question, and what the card waited for before is kept in the event (`replaced`) only.
- **A store in memory reads through its writer**: a second connection would see another, empty database. A
  store on a file reads through read-only connections.
- **A card created in `todo` or `review`** starts at `entry_seq = 1`: it has entered that column once.
- **A card returned by the merge queue** loses its verdict as well as its validation, as every card that
  leaves `done` does; the plan's §9.4 only names the validation.
- **`CardFilter::archived`** lists the archived cards instead of the live ones.
- **Reopening a merged card forgets the merge** (`merged_sha`, `merged_at`), as the plan's §7.2 now says (it
  first kept them): kept, the second merge is refused as « already merged », and a freeze on the card lifts before it.
  The journal holds the history (`card.merged`, then `card.reopened`). A freeze reads the state of the cards it
  waits for, not past events: one that still waits for another trigger waits for this card's next merge too.
- **A card reopened while its merge ran is not marked merged.** The user may reopen at any time; marking it
  would refuse the merge of what is validated next. `card.merged` is still journaled, since the branch moved.
