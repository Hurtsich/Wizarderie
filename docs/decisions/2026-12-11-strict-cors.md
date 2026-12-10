# Strict CORS in `wzdr-server` for the desktop shell

**Date:** 2026-12-11
**Context:** The Tauri desktop webview runs on `tauri://localhost` (Linux/macOS) or `http://tauri.localhost` (Windows), and on `http://localhost:5173` during `tauri dev`. Because frontend `fetch` requests carry `Authorization: Bearer <token>`, the webview sends CORS preflight `OPTIONS` requests without a token and requires `Access-Control-Allow-Origin` on responses.

## Decision

Implement a strict CORS layer directly inside `crates/wzdr-server/src/auth.rs` without adding a new crate dependency (`tower-http`):

1. Validate `Host` and `Origin` before bearer authentication so disallowed origins are rejected with `403` even on preflight requests.
2. Answer `OPTIONS` preflights from allowed origins with `204 No Content` and no bearer token required.
3. Echo the exact validated `Origin` in `Access-Control-Allow-Origin` (never `*`) together with `Vary: Origin`, `Access-Control-Allow-Methods: GET, POST, PUT, PATCH, DELETE, OPTIONS`, and `Access-Control-Allow-Headers: Authorization, Content-Type, Accept, Last-Event-ID`.
4. Gate `http://localhost:5173` behind `cfg!(debug_assertions)` so release builds never accept the Vite dev server origin.

## Consequences

- No new workspace dependency is needed (respects GC13).
- Release binaries strictly limit cross-origin access to the desktop shell origins (`tauri://localhost` and `http://tauri.localhost`) and the server's own loopback origin.
