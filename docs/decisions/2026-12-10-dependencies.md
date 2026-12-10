# Dependencies

Pinned once, here. A requirement `~x.y` (or `~x.y.z` in `app/package.json`) holds the minor: moving it is a
card's decision, and `Cargo.lock` and `app/package-lock.json` are committed.

## Rust

| Crate | Pin | For |
|---|---|---|
| `serde`, `serde_json` | 1.0 | every type of the API and the journal |
| `thiserror` | 2.0 | error types |
| `toml` | 1.2 | `config.toml` |
| `utoipa` | 6.0 | the OpenAPI document from the handlers |
| `utoipa-axum` | 0.3 | the same, wired to the routes; it requires `utoipa` 6 and `axum` 0.8 |
| `rusqlite` (`bundled`) | 0.44 | the store |
| `sha2` | 0.11 | token hashes, migration checksums, the skills manifest |
| `getrandom` | 0.4 | tokens, session ids |
| `tokio`, `tokio-stream` | 1.54, 0.1 | the server and the supervisor |
| `axum` | 0.8 | routes and SSE |
| `rust-embed`, `mime_guess` | 8.14, 2.0 | the page's files in the binary |
| `tracing`, `tracing-subscriber` | 0.1, 0.3 | the server's own log |
| `clap` (`derive`, `env`) | 4.6 | the command line |
| `ureq` (`json`) | 3.6 | the command line's HTTP client, blocking |
| `libc` | 0.2 | process groups (`killpg`); the descriptor a sandbox reads its environment from (`memfd_create`, `fcntl`) |
| `dirs` | 7.0 | the data folder of each platform |
| `time` (`formatting`) | 0.3 | dates printed for a human |
| `portable-pty` | 0.9 | the lead's terminal |
| `tauri`, `tauri-build` | 2.13, 2.8 | the desktop shell (2.x; 3 is a pre-release) |
| `tempfile` (dev) | 3.27 | tests |

## Front

| Package | For |
|---|---|
| `react`, `react-dom` 19 | the page |
| `@tanstack/react-query` 5 | server state |
| `react-router` 7 | the page's routes (8 exists; the plan names 7) |
| `@xterm/xterm` 6, `@xterm/addon-fit` | the lead's terminal |
| `@tauri-apps/api` 2, `@tauri-apps/cli` 2 | the shell's IPC and its tooling |
| `vite` 8, `@vitejs/plugin-react` | the build |
| `tailwindcss` 4, `@tailwindcss/vite` | styles |
| `typescript` 5.9 | types; not 7, which `openapi-typescript` (`^5`) and `typescript-eslint` (`<6.1`) refuse |
| `vitest`, `jsdom`, `@testing-library/react` | unit tests |
| `@playwright/test` | browser tests |
| `eslint`, `typescript-eslint` | lint |
| `openapi-typescript` | `schema.d.ts` from `openapi.json` |

Not named by the plan, required by the ones above: `@testing-library/dom` (a peer of the testing library),
`@eslint/js` (ESLint's recommended rules), `@types/react`, `@types/react-dom`, `@types/node` (the types of
React and of the configuration files).

## Which crate declares what

Each manifest declares what the plan gives its crate to do, so that a later card fills code without touching a
manifest. A declared crate nobody uses yet costs build time only. Two are not obvious: `getrandom` in `wzdr-harness` (the
Claude Code adapter starts a session under a fresh UUID), `time` in `wzdr-core` (a reason or a digest that
names an instant).
