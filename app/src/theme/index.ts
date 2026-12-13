/**
 * The theme (plan §12): the mode the user chose, the sky it gives at this minute, and the page painted for it.
 * `startTheme` runs before React renders: it sets `data-theme` and the ten backgrounds that drift (inline
 * `--wz-<name>`), then ticks on each minute and when the page is seen again. The clock is injectable.
 */
import { MOVING, painted, skyAt } from './cycle';
import { parsePlace, type Place } from './sun';

export type ThemeMode = 'auto' | 'light' | 'dark';

/** The browser's copy of the user's choice, read before the first paint. */
export const THEME_KEY = 'wzdr.theme';
/** An ISO date that replaces the system clock, so that a suite never depends on the hour it runs at. */
export const CLOCK_KEY = 'wzdr.clock';
/** The browser's copy of the setting `ui.location`, so that the first paint already knows the place. */
export const PLACE_KEY = 'wzdr.location';

/** What the theme touches, so that a test passes a fake clock and a fake root. */
export interface ThemeEnv {
  root: HTMLElement;
  now: () => Date;
  /** A background's value in the scheme the root wears, with no inline value. */
  baseOf: (name: string) => string;
  /** Runs `update` in a cross-fade of the whole page, or at once where the browser cannot. */
  transition: (update: () => void) => void;
}

function isMode(value: unknown): value is ThemeMode {
  return value === 'auto' || value === 'light' || value === 'dark';
}

function read(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function write(key: string, value: string | null): void {
  try {
    if (value === null) window.localStorage.removeItem(key);
    else window.localStorage.setItem(key, value);
  } catch {
    // No storage: the choice lasts as long as the page.
  }
}

function systemNow(): Date {
  const pinned = read(CLOCK_KEY);
  const date = pinned ? new Date(pinned) : null;
  return date && !Number.isNaN(date.getTime()) ? date : new Date();
}

function systemEnv(): ThemeEnv {
  const root = document.documentElement;
  return {
    root,
    now: systemNow,
    baseOf: (name) => getComputedStyle(root).getPropertyValue(`--wz-${name}`).trim(),
    transition: (update) => {
      const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
      if (typeof document.startViewTransition === 'function' && !reduced) document.startViewTransition(update);
      else update();
    },
  };
}

let env: ThemeEnv | null = null;
let place: Place | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
const listeners = new Set<() => void>();

export function getThemeMode(): ThemeMode {
  const value = read(THEME_KEY);
  return isMode(value) ? value : 'auto';
}

/** Paints the page for this minute. `byClock`: the scheme may change because time passed, not because of a choice. */
function apply(byClock: boolean): void {
  const current = env ?? systemEnv();
  const { root } = current;
  const sky = skyAt(current.now(), place, getThemeMode());
  const flips = root.dataset.theme !== undefined && root.dataset.theme !== sky.scheme;

  const paint = () => {
    // The base is read from the style sheet at the scheme, so the inline values come off first.
    for (const name of MOVING) root.style.removeProperty(`--wz-${name}`);
    root.dataset.theme = sky.scheme;
    if (sky.turn > 0) {
      for (const name of MOVING) {
        // A root with no style sheet (a test page, a failed load) has no base to drift from: leave it unpainted.
        const base = current.baseOf(name);
        if (base) root.style.setProperty(`--wz-${name}`, painted(base, sky.scheme, sky.turn));
      }
    }
  };

  if (byClock && flips) current.transition(paint);
  else paint();
}

function untilNextMinute(now: Date): number {
  return 60_000 - (now.getTime() % 60_000) + 50;
}

/**
 * Sets the theme from the clock before React renders; ticks on each minute and when the page becomes visible
 * again. Returns what stops it (for a test).
 */
export function startTheme(custom?: ThemeEnv): () => void {
  stopTheme();
  env = custom ?? systemEnv();
  place = parsePlace(read(PLACE_KEY));
  apply(false);

  const tick = () => {
    apply(true);
    timer = setTimeout(tick, untilNextMinute(env?.now() ?? new Date()));
  };
  timer = setTimeout(tick, untilNextMinute(env.now()));
  const seen = () => {
    if (document.visibilityState === 'visible') apply(true);
  };
  document.addEventListener('visibilitychange', seen);
  return () => {
    document.removeEventListener('visibilitychange', seen);
    stopTheme();
    env = null;
  };
}

function stopTheme(): void {
  if (timer !== undefined) clearTimeout(timer);
  timer = undefined;
}

export function setThemeMode(mode: ThemeMode): void {
  write(THEME_KEY, mode);
  apply(false);
  listeners.forEach((listener) => listener());
}

/** Applies the setting `ui.theme` of the server (`null`: not set), as `followServer` does for the language. */
export function followServerTheme(value: string | null, isUser: boolean): void {
  if (isUser && isMode(value)) setThemeMode(value);
}

/** The place the sun's hours are computed for: the setting `ui.location` (`null`: none, fixed hours). */
export function setThemePlace(setting: string | null): void {
  const next = parsePlace(setting);
  write(PLACE_KEY, next ? setting : null);
  place = next;
  apply(false);
  listeners.forEach((listener) => listener());
}

export function getThemePlace(): Place | null {
  return place;
}

export function subscribeTheme(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** The instant the theme reads: the pinned one of `wzdr.clock` when there is one. */
export function themeNow(): Date {
  return (env ?? systemEnv()).now();
}
