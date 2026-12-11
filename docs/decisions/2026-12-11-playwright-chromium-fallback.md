# Playwright Chromium fallback (`app/playwright.config.ts`)

**Context.** `@playwright/test` (`1.65.2`) pins `chromium_headless_shell-1255`. When that revision is absent from `~/.cache/ms-playwright` (for example on an unprimed host or inside a read-only sandbox bubble where `npx playwright install` cannot write to the cache), `chromium.executablePath()` points to a missing binary and `playwright test` fails immediately at launch. On this host prior to installing revision `1255`, only revision `1243` was present in `~/.cache/ms-playwright`.

**Decision.** Keep a cache fallback in `app/playwright.config.ts` outside the C14/C14b file list (GC16):

- Prefer `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` when set, then Playwright's pinned browser (`chromium_headless_shell-<revision>` derived from `chromium.executablePath()`, or `chromium.executablePath()` itself).
- Only when neither pinned executable exists on disk, scan the Playwright cache directory for `chromium_headless_shell-*` in reverse order and use the first existing `chrome-headless-shell` binary.
- Whenever the fallback is used, log one line to `stderr` naming the missing pinned path and the unpinned revision actually used.

**Consequences.** When the fallback triggers, the browser suite runs against an **unpinned** Chromium revision (such as `1243` instead of `1255`) rather than failing to launch. Installing the pinned revision (`cd app && npx playwright install chromium-headless-shell`) restores pinned execution with no fallback and no `stderr` notice.
