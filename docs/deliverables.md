# Deliverables

A project keeps what its cards made for somebody to use in one folder of **finals only**; each card has a
kitchen apart for its drafts.

```
<home>/projects/<slug>/
  deliverables/<domain>/<element>/
      <file>…                 the current files — one version of each
      README.md               what it is · delivered on · from card #<id> · validated: yes|no (by, on)
      versions/<YYYY-MM-DD>/  a file that was replaced, under its name (…-2, -3: that folder already holds the name)
  work/<id>-<slug>/           the card's kitchen: drafts, proofs, intermediate files
```

`<slug>` is the card's title in lower-case letters, digits and `-`, 40 characters at most: an accented Latin letter is
written plain (`ç` as `c`, `œ` as `oe`), and the name stops between two words unless the first one is longer than
that. The folder is found again by its `<id>-`: it keeps the name it was made under.

## Delivering

`wzdr deliver <card> <file> --element <domain>/<element> [--what <text>]` ([command](cli.md),
[route](api.md)). The user and the lead deliver for any card, an agent for its own.

- The file is in the card's `work/` folder or its worktree, symlinks followed. The **server** copies it: an
  agent's sandbox sees `deliverables/` read-only. The source stays where it was.
- One command delivers one file, and replaces the file of the same name **only**: that one moves to
  `versions/<date>/` (the first of `<date>`, `<date>-2`, `<date>-3`… holding no file of that name) and the
  element's other files stay current.
- `<domain>` and `<element>` are `a-z`, `0-9` and `-`. A file cannot be delivered as `README.md`,
  `versions`, a hidden name (`.…`) or a name with a control character, nor under a name that differs only by
  its case from one the element holds.
- The files in the element's folder (`README.md` and `versions/` aside), the current rows of the
  [`deliverables` table](data-model.md) and the list of the read-me are the same set. A delivery that cannot
  be recorded leaves the folder as it was.
- Dates are UTC.

`README.md` is written by the server from the table, never by hand: one line for each current file, with its
`--what` as given for that version. « Validated » is the state of the card that delivered the file; the
read-me is rewritten when that card is validated, reopened, or sent back by the merge queue.

## Opening

The « Deliverables » page, and the sheet of the card that delivered, list each file: its name opens it in a new
tab, and a button copies its full path. An HTML page, a PDF, a raster image, text or Markdown is shown;
any other kind, SVG included, is downloaded. A file is shown as a document that runs no script and loads
nothing beside itself ([security](security.md#a-delivered-file)): put styles and pictures inside the file.

## An example

A card of the project `demo` delivers its guide, then a second version of it, from its worktree:

```text
wzdr deliver 1 guide.md --element docs/guide --what "The user guide"
wzdr deliver 1 guide.md --element docs/guide --what "The user guide, with the install steps"
```

```text
<home>/projects/demo/deliverables/docs/guide/guide.md
<home>/projects/demo/deliverables/docs/guide/README.md
<home>/projects/demo/deliverables/docs/guide/versions/2026-12-10/guide.md
```

The read-me, before the card is validated:

```markdown
# docs/guide

Written by the board from its record: do not edit.

- `guide.md` — The user guide, with the install steps · delivered on 2026-12-10 from card #1 · validated: no
```

and after: `… from card #1 · validated: yes (user, 2026-12-10)`.
