# A refused permission ends a run « blocked »

A headless session has nobody to grant a permission: the refused tool leaves a turn that ends `success` (M14).
Counted as the harness failing, it was retried and, three times in a row, suspended the harness for every card.
It is the agent's or the card's trouble.

- **An end of its own.** `SessionEnd::Blocked { tool, reason }` becomes the cause `blocked`, of class `agent`:
  nothing is retried, the harness is not suspended, the run is charged to the card and the lead's digest says
  the run's note, which names the refused tools.
- **The board first.** As for a completed session: a card handed over or a request asked in spite of the
  refusal ends the run `delivered` or `asked`; a card taken from its run, `recalled`.
- **What wins over it.** A refused login or a spent quota: they hold for every card and must suspend the
  harness. It wins over an API error or a crash of the same process, read as what followed the refusal: an
  outage right after a refusal is then not retried, and the lead relaunches the card.
- **`reason` is the harness's words** (the first `permission_denied` line), which may quote the refused
  command. It stays in the run's note, its event and the digest, cut there to 200 characters.
