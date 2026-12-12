/**
 * The day's turn (plan §12.2): which scheme the page wears at an instant, and how far into the hour round the sun's
 * crossing it is. Text is never mixed — only the backgrounds drift toward a dusk tint, and the scheme flips once,
 * at the crossing. Pure: the instant is an argument.
 */
import { mix } from './colour';
import type { ThemeMode } from './index';
import { sunDay, type Place } from './sun';

/** The hour of the transition, centred on the crossing. */
export const WINDOW_MS = 3_600_000;
/** The most a background is moved toward the tint (measured, N1: at 10 % the worst text pair holds 4.62:1). */
export const SHARE = 0.1;
export const TINT = { light: '#b37736', dark: '#aa705b' } as const;
/** The backgrounds that drift; text, borders, the accent and the state colours keep their value. */
export const MOVING = [
  'bg',
  'surface',
  'surface-muted',
  'surface-hover',
  'accent-soft',
  'info-soft',
  'success-soft',
  'warning-soft',
  'danger-soft',
  'neutral-soft',
] as const;

export interface Sky {
  scheme: 'light' | 'dark';
  /** 0 outside the hour, 1 at the crossing, in 0..1. */
  turn: number;
}

/** Without a place: an equinox day, everywhere. */
const FALLBACK_RISE_HOUR = 7;
const FALLBACK_SET_HOUR = 19;
const DAY_MS = 86_400_000;

interface Crossing {
  at: Date;
  kind: 'rise' | 'set';
}

/** The crossings of the day before, the day and the day after `now`, so that a window over midnight is seen. */
function crossings(now: Date, place: Place | null): Crossing[] {
  const found: Crossing[] = [];
  for (const offset of [-1, 0, 1]) {
    if (place) {
      const day = sunDay(new Date(now.getTime() + offset * DAY_MS), place);
      if (day.rise) found.push({ at: day.rise, kind: 'rise' });
      if (day.set) found.push({ at: day.set, kind: 'set' });
    } else {
      const [y, m, d] = [now.getFullYear(), now.getMonth(), now.getDate() + offset];
      found.push({ at: new Date(y, m, d, FALLBACK_RISE_HOUR), kind: 'rise' });
      found.push({ at: new Date(y, m, d, FALLBACK_SET_HOUR), kind: 'set' });
    }
  }
  return found.sort((a, b) => a.at.getTime() - b.at.getTime());
}

export function skyAt(now: Date, place: Place | null, mode: ThemeMode): Sky {
  if (mode !== 'auto') return { scheme: mode, turn: 0 };
  // A day the sun does not cross the horizon: no transition, the sun's side.
  const polar = place ? sunDay(now, place).polar : null;
  if (polar) return { scheme: polar === 'day' ? 'light' : 'dark', turn: 0 };

  const events = crossings(now, place);
  const t = now.getTime();
  const before = events.filter((event) => event.at.getTime() <= t).at(-1);
  const after = events.find((event) => event.at.getTime() > t);
  const last = before ?? after;
  if (!last) return { scheme: 'light', turn: 0 };
  const scheme = before ? (before.kind === 'set' ? 'dark' : 'light') : after?.kind === 'rise' ? 'dark' : 'light';
  const nearest = Math.min(
    before ? t - before.at.getTime() : Infinity,
    after ? after.at.getTime() - t : Infinity,
  );
  return { scheme, turn: Math.max(0, 1 - nearest / (WINDOW_MS / 2)) };
}

/** What a background is painted at `turn` of the hour: its value in the scheme, `turn × SHARE` toward the tint. */
export function painted(base: string, scheme: 'light' | 'dark', turn: number): string {
  return mix(base, TINT[scheme], turn * SHARE);
}

export interface Hours {
  rise: Date | null;
  set: Date | null;
  polar: 'day' | 'night' | null;
}

/** The two hours of the local day of `now`, for the switch's title. */
export function hoursOf(now: Date, place: Place | null): Hours {
  const polar = place ? sunDay(now, place).polar : null;
  const sameDay = (a: Date) =>
    a.getFullYear() === now.getFullYear() && a.getMonth() === now.getMonth() && a.getDate() === now.getDate();
  const today = crossings(now, place).filter((event) => sameDay(event.at));
  return {
    rise: today.find((event) => event.kind === 'rise')?.at ?? null,
    set: today.find((event) => event.kind === 'set')?.at ?? null,
    polar,
  };
}
