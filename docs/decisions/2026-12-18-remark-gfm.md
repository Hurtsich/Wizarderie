# GFM rendering in the documentation tab

**Choice.** `remark-gfm` pinned to `~4.0.1` in `app/package.json`, used by `DocMarkdown` only (`MarkdownText` stays unchanged). Extended to `MarkdownText` on 2026-12-24, for the tables of a card's text and comments.

**Licence.** MIT.

**Weight.** Unpacked package size 21.99 kB (`npm view remark-gfm@4.0.1 dist.unpackedSize`: 21 993 bytes), 18 packages added to `app/package-lock.json`.

**What stays escaped.** `DocMarkdown` uses `react-markdown` without `allowDangerousHtml` and without `dangerouslySetInnerHTML`: raw HTML blocks and inline tags are emitted as escaped text nodes, and `defaultUrlTransform` strips unsafe schemes such as `javascript:`. Markdown images (`![alt](url)`) are overridden to render as their alternative text (`<span>`), avoiding any automatic outbound HTTP requests (GC11, GC35). Relative links to documentation pages are routed internally via `onNavigate`, links to non-documentation repository files render as plain text, and `http(s)` links open in a new tab with `rel="noreferrer noopener"`.

**Why this plug-in.** The repository's documentation pages (`docs/`) rely extensively on GFM tables, which `react-markdown` without `remark-gfm` renders as flat paragraphs of pipe characters (measured, V4). `remark-gfm` adds GFM tables, disabled task-list checkboxes, and autolinks while preserving React JSX rendering and HTML escaping.
