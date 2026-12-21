/**
 * The system clock of every test: `Date` is frozen at a local noon, so that what the theme reads when a test does
 * not inject its own clock (`setThemeMode`, `setThemePlace` with no `startTheme`) never depends on the hour the
 * suite runs at. Only `Date` is faked: timers, `waitFor` and the like keep running.
 */
import { afterEach, beforeEach, vi } from 'vitest';

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(new Date(2026, 5, 21, 12, 0));
});

afterEach(() => {
  vi.useRealTimers();
});
