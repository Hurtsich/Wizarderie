import { describe, expect, it } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';
import { contrast, palette } from './colour';
import { MOVING, painted, SHARE, skyAt, WINDOW_MS } from './cycle';

const TOKENS = fs.readFileSync(path.resolve(import.meta.dirname, '../styles/tokens.css'), 'utf8');

/** §12.3: a state's word on its soft fill is text like any other (C26 raised it from 3). */
const STATE_BAR = 4.5;
const TEXT_BAR = 4.5;

const at = (hour: number, minute: number, second = 0) => new Date(2026, 5, 21, hour, minute, second);

describe('skyAt', () => {
  it('t04_turns_round_the_sunset_and_the_sunrise', () => {
    const turn = (date: Date) => skyAt(date, null, 'auto');
    expect(turn(at(18, 29))).toEqual({ scheme: 'light', turn: 0 });
    expect(turn(at(18, 45))).toEqual({ scheme: 'light', turn: 0.5 });
    const justBefore = turn(at(18, 59, 59));
    expect(justBefore.scheme).toBe('light');
    expect(justBefore.turn).toBeGreaterThan(0.99);
    expect(justBefore.turn).toBeLessThan(1);
    expect(turn(at(19, 0))).toEqual({ scheme: 'dark', turn: 1 });
    expect(turn(at(19, 15))).toEqual({ scheme: 'dark', turn: 0.5 });
    expect(turn(at(19, 31))).toEqual({ scheme: 'dark', turn: 0 });

    // The mirror, at 07:00.
    expect(turn(at(6, 29))).toEqual({ scheme: 'dark', turn: 0 });
    expect(turn(at(6, 45))).toEqual({ scheme: 'dark', turn: 0.5 });
    expect(turn(at(6, 59, 59)).scheme).toBe('dark');
    expect(turn(at(7, 0))).toEqual({ scheme: 'light', turn: 1 });
    expect(turn(at(7, 15))).toEqual({ scheme: 'light', turn: 0.5 });
    expect(turn(at(7, 31))).toEqual({ scheme: 'light', turn: 0 });
    // Over midnight.
    expect(turn(new Date(2026, 5, 21, 0, 0))).toEqual({ scheme: 'dark', turn: 0 });
  });

  it('t04_a_polar_day_is_light_at_every_hour', () => {
    const pole = { latitude: 78, longitude: 15 };
    for (let hour = 0; hour < 24; hour += 1) {
      expect(skyAt(new Date(Date.UTC(2026, 5, 21, hour, 30)), pole, 'auto'), `${hour}h`).toEqual({
        scheme: 'light',
        turn: 0,
      });
      expect(skyAt(new Date(Date.UTC(2026, 11, 21, hour, 30)), pole, 'auto'), `${hour}h`).toEqual({
        scheme: 'dark',
        turn: 0,
      });
    }
  });

  it('t04_a_place_gives_the_suns_own_hours', () => {
    const paris = { latitude: 48.85, longitude: 2.35 };
    // Sunset in Paris on the longest day is about 19:58 UTC: the page is still light an hour before, dark an hour after.
    expect(skyAt(new Date('2026-06-21T19:00:00Z'), paris, 'auto').scheme).toBe('light');
    expect(skyAt(new Date('2026-06-21T21:00:00Z'), paris, 'auto').scheme).toBe('dark');
    // A window over midnight UTC is seen: at 23:30 Pacific-side longitudes the sunset of the day before counts.
    expect(skyAt(new Date('2026-06-21T00:10:00Z'), { latitude: 0, longitude: -170 }, 'auto').scheme).toBe('light');
  });

  it('t05_a_forced_mode_never_turns', () => {
    expect(skyAt(at(12, 0), null, 'dark')).toEqual({ scheme: 'dark', turn: 0 });
    expect(skyAt(at(0, 0), null, 'light')).toEqual({ scheme: 'light', turn: 0 });
    expect(skyAt(at(18, 45), null, 'light')).toEqual({ scheme: 'light', turn: 0 });
  });
});

describe('the hour', () => {
  it('t06_stays_readable_at_each_of_the_forty_steps', () => {
    const lowest = { text: Infinity, state: Infinity };
    for (const scheme of ['light', 'dark'] as const) {
      const base = palette(TOKENS, scheme);
      for (let step = 1; step <= 20; step += 1) {
        const turn = step / 20;
        const colour = (name: string) =>
          (MOVING as readonly string[]).includes(name) ? painted(base[name], scheme, turn) : base[name];
        const where = `${scheme} at ${turn}`;

        const textPairs: [string, string][] = [];
        for (const text of ['text', 'text-muted']) {
          for (const ground of ['bg', 'surface', 'surface-muted', 'surface-hover']) textPairs.push([text, ground]);
        }
        textPairs.push(['accent', 'surface'], ['danger', 'surface'], ['text-inverse', 'accent']);
        expect(textPairs).toHaveLength(11);
        // The terminal is dark in both themes and never moves: its pair is held with the rest.
        textPairs.push(['terminal-text', 'terminal-bg']);
        for (const [fore, back] of textPairs) {
          const ratio = contrast(colour(fore), colour(back));
          lowest.text = Math.min(lowest.text, ratio);
          expect(ratio, `${fore} on ${back}, ${where}`).toBeGreaterThanOrEqual(TEXT_BAR);
        }

        for (const state of ['accent', 'info', 'success', 'warning', 'danger', 'neutral']) {
          const ratio = contrast(colour(state), colour(`${state}-soft`));
          lowest.state = Math.min(lowest.state, ratio);
          expect(ratio, `${state} on ${state}-soft, ${where}`).toBeGreaterThanOrEqual(STATE_BAR);
        }
      }
    }
    // What the palette holds today, printed so that a reviewer reads it.
    process.stdout.write(
      `lowest text pair ${lowest.text.toFixed(2)}:1, lowest state pair ${lowest.state.toFixed(2)}:1 (share ${SHARE}, window ${WINDOW_MS / 60_000} min)\n`,
    );
  });
});
