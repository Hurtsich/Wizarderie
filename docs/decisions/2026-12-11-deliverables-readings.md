# Deliverables: readings of the plan (§14, C16)

## What the server checks of a source

The agent writes in both folders a file may come from, and the server reads with the user's rights. Checking
the path and then opening it would let a folder swapped for a link between the two copy any file of the user
into `deliverables/`, which agents read. So the server checks the **file it opened**: on Linux, the path the
kernel gives for the descriptor (`/proc/self/fd`) must be under the card's folders. macOS has no `/proc` and
the engine allows no `unsafe` for `F_GETPATH`: there the path must still resolve to itself and to the same
inode, which narrows the window without closing it. Not tried on macOS.

## Choices the plan did not make

- Refused names: `README.md` and `versions` (the folder's own), hidden names (the server's temporary files
  are some), control characters (they would break the read-me), and a name differing only by case from a
  current one (one file on macOS, two rows).
- `<date>` is the UTC day.
- The read-me gives one line per current file, with that version's own `--what`: a new version delivered
  without one loses the description.
- The read-me is rewritten on `card.reopened` and `card.returned` as on `card.validated`: « validated »
  follows the card, and both take the validation back.
- A read-me that cannot be written after the record is logged; the delivery stands.
- One lock in the server for all elements: simpler than one per element, and a delivery is rare.
- `POST` answers 201, as the other creations. `GET` requires `project`; only `all=1` adds replaced files.

## Known limits

- A file delivered by the user or the lead on a card already validated reads « validated: yes »: the state
  is the card's, not the file's.
- A server killed between the move of the files and the record leaves a file with no row; the next delivery
  of that name keeps it under `versions/`.
- An agent is given no variable naming its `work/` folder: the skill finds it from `WZDR_CONTEXT`, which
  holds as long as `runs/` and `projects/` are both under the tool's home.

## Files outside the card's list

`wzdr-store/src/record.rs` (the new event kind: `record()` refuses any other), the tests of
`wzdr-store/src/migrate.rs` (they played the real list as if it held the kernel alone),
`wzdr-store/tests/migrations.rs` (table, index, schema version and checksum) and the « not built » half of a
test of `wzdr/tests/cli.rs`.
