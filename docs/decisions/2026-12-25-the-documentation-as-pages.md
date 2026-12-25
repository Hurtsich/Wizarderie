# The documentation is also committed as pages, and its figures are data

Date: 2026-12-25.

## Context

The guide was Markdown, read on the forge or in the « Docs » tab of a running application. The user asked for a
documentation a person can read as web pages, in English and French, where every explanation has a schema and a
graph.

## Decision

- **One source.** `docs/guide/{en,fr}` and the reference in `docs/*.md`. `make docs` makes `docs/html/`, which is
  committed: it opens from a clone, with no server, no network and no script. `make check` compares it.
- **A figure is named, not drawn, in the Markdown**: a ```` ```figure ```` block holds an id, so the two languages
  keep the same code blocks. The figure is data (`app/src/components/docs/figures/defs.ts`), its words in both
  languages, drawn by one renderer for the « Docs » tab and for the pages.
- **A schema shows links**: boxes in rows, named arrows that say who acts on what, zones for what is inside and
  outside — and, for the worktrees, branches leaving the main one and coming back. Boxes merely laid side by side
  were tried and explained nothing on their own. **A graph** is a flow of states or a sequence of exchanges. All
  are SVG, 360 units wide, so their text stays readable on a phone. Rows and arrows are placed by the data, not by
  a layout engine: a new figure is looked at, in both languages.
- **A front page per language** (`index.html`, `index.fr.html`): the main drawing, then three ways in, each page
  with the sentence the guide's first page gives it.
- **The pictures of the application are files**, in `docs/html/images/{en,fr}/`, taken by `npm run screens` (in
  `app/`, after `make build`) on a demonstration project in `/tmp/demo`. No check takes them again, since a
  browser does not draw the same bytes twice: `make check` only says that each picture shown exists, each one
  kept is shown, and `docs/html/` stays under 5 MB. A change of a screen comes with its pictures taken again.
  They are bundled in the application too, for the « Docs » tab.
  Both write each picture's `width` and `height`, which `make docs` reads in the files (into `pictures.json`):
  pictures load late, and a page that grew after a jump left a link to a section above the wrong heading.
- **French quotes hold their words** (`guillemets.ts`): the space just inside « and » is made unbreakable when a
  page is rendered, not in the sources, and never in code.
  This narrows « an image renders as its words » ([remark-gfm](2026-12-18-remark-gfm.md)) for these files alone:
  any other address still renders as words and is never fetched, and `crates/wzdr/tests/guide.rs` refuses it in
  the guide.
- **No new dependency**: the generator renders React with `react-dom/server` through Vite, which the page already
  uses. A diagram library (Mermaid) would add a large one, a script in every page, and layouts that shrink to
  nothing at 390 px.
- **The rule of the two figures is for the guide.** The reference pages are lookup tables in English and carry
  none.

## Consequences

A change to a page under `docs/`, the decisions aside, comes with `make docs` in the same commit. A new shape of
figure is a change to the renderer.
