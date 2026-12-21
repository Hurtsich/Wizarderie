import fs from 'node:fs';
import path from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { palette } from './colour';
import { MOVING } from './cycle';
import { setThemeMode, setThemePlace, startTheme, THEME_KEY, type ThemeEnv } from './index';

const TOKENS = fs.readFileSync(path.resolve(import.meta.dirname, '../styles/tokens.css'), 'utf8');

let stop: (() => void) | null = null;
let instant = new Date(2026, 5, 21, 12, 0);
let transitions = 0;

/** A root of its own and a clock the test moves; the style sheet's base values come from `tokens.css`. */
function start(): HTMLElement {
  const root = document.createElement('div');
  const env: ThemeEnv = {
    root,
    now: () => instant,
    baseOf: (name) => palette(TOKENS, root.dataset.theme === 'dark' ? 'dark' : 'light')[name],
    transition: (update) => {
      transitions += 1;
      update();
    },
  };
  stop = startTheme(env);
  return root;
}

const inline = (root: HTMLElement, name: string) => root.style.getPropertyValue(`--wz-${name}`);

beforeEach(() => {
  window.localStorage.clear();
  window.localStorage.setItem(THEME_KEY, 'auto');
  instant = new Date(2026, 5, 21, 12, 0);
  transitions = 0;
});

afterEach(() => {
  stop?.();
  stop = null;
  vi.restoreAllMocks();
  setThemePlace(null);
  window.localStorage.clear();
});

describe('startTheme', () => {
  it('t08_leaves_a_background_unpainted_when_the_page_has_no_base_for_it', () => {
    instant = new Date(2026, 5, 21, 18, 45);
    const root = document.createElement('div');
    const env: ThemeEnv = { root, now: () => instant, baseOf: () => '', transition: (update) => update() };
    stop = startTheme(env);
    for (const name of MOVING) expect(inline(root, name)).toBe('');
  });

  it('t08_paints_the_ten_backgrounds_at_a_turn_and_none_outside_it', () => {
    instant = new Date(2026, 5, 21, 18, 45);
    const root = start();
    expect(root.dataset.theme).toBe('light');
    for (const name of MOVING) expect(inline(root, name), name).toMatch(/^#[0-9a-f]{6}$/);
    expect(inline(root, 'text')).toBe('');
    expect(inline(root, 'border')).toBe('');
    stop?.();

    instant = new Date(2026, 5, 21, 12, 0);
    const noon = start();
    for (const name of MOVING) expect(inline(noon, name), name).toBe('');
  });

  it('t08_a_change_by_the_clock_asks_for_a_view_transition_and_one_by_the_user_does_not', () => {
    instant = new Date(2026, 5, 21, 18, 59);
    const root = start();
    expect(transitions).toBe(0); // the first paint is never faded
    expect(root.dataset.theme).toBe('light');

    instant = new Date(2026, 5, 21, 19, 0);
    Object.defineProperty(document, 'visibilityState', { value: 'visible', configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
    expect(root.dataset.theme).toBe('dark');
    expect(transitions).toBe(1);

    // Dusk's drift on the same scheme is no flip: nothing is faded.
    instant = new Date(2026, 5, 21, 19, 10);
    document.dispatchEvent(new Event('visibilitychange'));
    expect(transitions).toBe(1);

    setThemeMode('light');
    expect(root.dataset.theme).toBe('light');
    expect(transitions).toBe(1);
    expect(window.localStorage.getItem(THEME_KEY)).toBe('light');
    for (const name of MOVING) expect(inline(root, name), name).toBe('');
  });

  it('t08_the_system_clock_in_the_hour_of_the_turn_paints_without_a_base_and_does_not_throw', () => {
    // No injected clock: `setThemeMode` reads `Date`, frozen by `test-clock.ts` inside the hour of the dusk.
    vi.setSystemTime(new Date(2026, 5, 21, 18, 45));
    expect(() => setThemeMode('auto')).not.toThrow();
    expect(document.documentElement.dataset.theme).toBe('light');
    vi.setSystemTime(new Date(2026, 5, 21, 20, 0));
    setThemeMode('auto');
    expect(document.documentElement.dataset.theme).toBe('dark');
    for (const name of MOVING) expect(document.documentElement.style.getPropertyValue(`--wz-${name}`), name).toBe('');
  });

  it('t08_ticks_on_the_next_minute', () => {
    vi.useFakeTimers();
    try {
      instant = new Date(2026, 5, 21, 18, 59);
      const root = start();
      expect(root.dataset.theme).toBe('light');
      instant = new Date(2026, 5, 21, 19, 1);
      vi.advanceTimersByTime(61_000);
      expect(root.dataset.theme).toBe('dark');
    } finally {
      stop?.();
      stop = null;
    }
  });
});
