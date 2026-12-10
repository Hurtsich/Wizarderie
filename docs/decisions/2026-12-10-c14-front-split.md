# C14 front and E2E split (C14 / C14b)

**Context.** In [the plan of I1](../plans/I1.md) (§16, §17), card **C14** sits in wave 4 (after C9, in parallel with C12 and C13). However, C14's tests 6–11 and verification steps 1–2 require the `wzdr` CLI and `wzdr serve` binary (C12), the engine dispatcher and fake harness (C10), and the merge queue (C13).

**Decision.** Split the delivery into two cards:

- **C14** delivers the front-end application (`app/src/`), the Markdown renderer choice and pin, the ESLint rule forbidding literal user-facing JSX text, `README.md` (« the first five minutes »), and the Vitest unit tests 1–5, verified by `make check` (`web` green) and browser inspection against a mock/test server.
- **C14b** (gated on C12, C13, and C14) delivers the Playwright browser suite (`app/e2e/board.spec.ts`, `app/e2e/card.spec.ts`, `app/e2e/smoke.spec.ts`, `app/e2e/support.ts`) covering tests 6–11 and `make build && make e2e` (`ui`) against `wzdr serve`, the fake harness, and the merge queue.
