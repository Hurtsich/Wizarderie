# The desktop application is installed by `make app`, and says what stops it

**Date:** 2026-12-24
**Context:** the only command the pages gave was `tauri dev`, whose window comes from
`http://localhost:5173`: an installed server refuses that origin, and rightly
([strict CORS](2026-12-11-strict-cors.md)). The window then showed the browser's sign-in form, which advised
`wzdr open` — the browser, not the application.

## Decision

- `make app` builds the page and runs `cargo install` twice: `wzdr`, then `wzdr-app` with
  `tauri/custom-protocol`, which embeds the page. Both land in Cargo's `bin`, where the application finds
  the server's program beside itself. No bundle, no new tool.
- In the application, a gate asks `GET /api/whoami` before any page and says the cause of a failure: the
  shell names its own before a colon (`server_stopped`, `binary_missing`, `start_failed`); a request with no
  readable answer after the shell reached the server is a refused origin. It asks again every 3 s, pages
  open or not: once they are, a failure is said above them and they are kept — unmounting them would lose
  what is typed and the lead's terminal view while the assistant restarts the server. This
  replaces the token form that [a stop with the window open](2026-12-11-stop-with-the-window-open.md)
  describes for a fresh load.

## Not chosen

- Opening the development origin in a release server: the rule stays.
- `tauri build` and a copy of the binary: a second tool and a path to compute, where `cargo install` puts the
  two programs side by side by itself.
