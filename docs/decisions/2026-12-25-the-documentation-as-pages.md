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
- **A schema** is boxes inside boxes, in HTML. **A graph** is a flow of states or a sequence of exchanges, in SVG
  360 units wide, so its text stays readable on a phone.
- **No new dependency**: the generator renders React with `react-dom/server` through Vite, which the page already
  uses. A diagram library (Mermaid) would add a large one, a script in every page, and layouts that shrink to
  nothing at 390 px.
- **The rule of the two figures is for the guide.** The reference pages are lookup tables in English and carry
  none.

## Consequences

A change to a page under `docs/`, the decisions aside, comes with `make docs` in the same commit. A new shape of
figure is a change to the renderer.
