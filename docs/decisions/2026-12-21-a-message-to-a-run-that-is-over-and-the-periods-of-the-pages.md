# A message to a run that is over is « not delivered », and a period is read back from now

**Context.** The operations routes and `wzdr run message` (plan of I4, §9.2, §13) leave two points open.

**Choice.**
- **A message to a run that is over answers `none`**, not a 409. The words are on the card first, as for any
  message; the answer says they reached nobody. The plan's tests ask both the engine (`message_run` on a run that
  ended) and the command (« not delivered: kept as a comment ») for that sentence, which a 409 could not give. An
  unknown run stays a 404, and `stop_run` keeps its 409 for a run that is over.
- **A period of consumption or performance is the last `days` × 24 h up to now** *(superseded by
  `2026-12-24-whole-utc-days-for-consumption-and-performance.md`: whole UTC days ending with today)*, not whole UTC days. The rows of
  consumption are still cut by UTC day, so a day at the edge of the period holds only the part of it that is in.
  A period of whole days would change what « 1 day » shows according to the hour it is asked.

**Why not the alternatives.** A 409 on a run that ended makes the person who wrote to it read an error for a
message that was kept; a period aligned on midnight UTC shows a different week at 00:01 than at 23:59.
