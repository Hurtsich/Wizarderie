# Server representation choices

Three details the plan leaves open for `wzdr-server`:

- **`CardDetail` (`GET /api/cards/{id}`)** flattens `Card` (`#[serde(flatten)]`) alongside `running`,
  `comment_count`, and `sub_cards`, so callers read the card's own fields directly at the top level while
  OpenAPI represents it cleanly with `allOf`.
- **`LeadWatch::present(now)`** stays `true` for 300 000 ms (5 minutes) after `POST /api/lead/session`
  without an active `wait` connection, and is always `true` while at least one `GET /api/lead/wait` is
  connected. That lets the UI distinguish `watching` (`present && armed`), `not watching` (`present && !armed`),
  and `absent` (`!present`).
- **`LeadInboxResponse` (`GET /api/lead/inbox`, `GET /api/lead/wait`)** returns `{notices, digest, cursor}`
  so both the CLI (`wzdr wait`, `wzdr inbox`) and the UI receive the formatted digest without duplicating
  `wzdr_core::lead::digest`.
