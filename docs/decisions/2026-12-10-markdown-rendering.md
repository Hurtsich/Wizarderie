# Markdown rendering in the card panel

**Choice.** `react-markdown` pinned to `~10.1.0` in `app/package.json`.

**Licence.** MIT.

**Weight.** Unpacked package size 52.6 kB (`npm view react-markdown@10.1.0 dist.unpackedSize`); the full production bundle built by `vite build` with `react-markdown` wired into `CardPanel` is 481.99 kB (140.63 kB gzip).

**HTML escaping.** `react-markdown` parses CommonMark into an AST (`remark-parse` → `remark-rehype` without `allowDangerousHtml` → `hast-util-to-jsx-runtime`) and renders React JSX elements directly without `dangerouslySetInnerHTML`. Raw HTML blocks and inline tags (such as `<script>alert(1)</script>` or `<b>…</b>`) are emitted as escaped text nodes (`&lt;script&gt;…`), and `defaultUrlTransform` strips non-safe schemes such as `javascript:` to an empty string.

**Why this package.** Zero `dangerouslySetInnerHTML`, native React 19 JSX output, no separate HTML sanitizer dependency needed, and TypeScript types included.
