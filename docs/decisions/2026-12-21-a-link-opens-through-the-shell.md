# A link in the desktop shell opens through one command of the shell

Date: 2026-12-21

## Context

`target="_blank"` on a link (`MarkdownText`, `RequestView`, `DocMarkdown`) is what `docs/security.md` relies on to
open an address outside the page. In the Tauri webview that attribute asks for a new window, and the shell had
no handler for it, no `tauri-plugin-opener` and no permission: the click did nothing.

## Decision

A sixth application command, `open_external(url)` (`app/src-tauri/src/external.rs`): it refuses anything that is
not an `http`/`https` address with no space or control character, then hands the address to the system's
opener (`xdg-open`, `open`, `explorer`) and does not wait. The page (`app/src/shell/externalLinks.ts`) takes the
click on an `a[target="_blank"]` with an `http(s)` address in the desktop shell only, and calls it.

## Why not `tauri-plugin-opener`

A new dependency, a plugin permission surface (`opener:default` also opens paths and `mailto:`), and a second
place where the rule « only http(s) » would have to be said. The command is thirty lines, its rule is the page's
own (GC19), and the capability stays « application commands only, no plugins ».

## Not verified here

A click in a real window under Linux: a headless run has no display for the shell. The command and the page's
routing are played by tests; the first launch of the desktop shell is the real try.
