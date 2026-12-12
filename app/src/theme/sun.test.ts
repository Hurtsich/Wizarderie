import { describe, expect, it } from 'vitest';
import { parsePlace, sunDay } from './sun';

/** A sample place, for tests only: a published almanac value, not an installation. */
const SAMPLE = { latitude: 48.85, longitude: 2.35 };

const minutes = (a: Date | null, b: Date | null) => ((b?.getTime() ?? NaN) - (a?.getTime() ?? NaN)) / 60_000;

describe('sunDay', () => {
  it('t01_the_day_is_as_long_as_the_almanac_says', () => {
    const june = sunDay(new Date('2026-06-21T12:00:00Z'), SAMPLE);
    const december = sunDay(new Date('2026-12-21T12:00:00Z'), SAMPLE);
    expect(Math.abs(minutes(june.rise, june.set) - (16 * 60 + 10))).toBeLessThanOrEqual(5);
    expect(Math.abs(minutes(december.rise, december.set) - (8 * 60 + 15))).toBeLessThanOrEqual(5);

    for (let day = 0; day < 365; day += 1) {
      const date = new Date(Date.UTC(2026, 0, 1 + day, 12));
      const equator = sunDay(date, { latitude: 0, longitude: 0 });
      const length = minutes(equator.rise, equator.set);
      expect(length, date.toISOString()).toBeGreaterThanOrEqual(12 * 60 + 2);
      expect(length, date.toISOString()).toBeLessThanOrEqual(12 * 60 + 12);
    }
  });

  it('t02_the_sun_stays_up_or_down_near_the_pole', () => {
    const polar = { latitude: 78, longitude: 15 };
    expect(sunDay(new Date('2026-06-21T12:00:00Z'), polar)).toEqual({ rise: null, set: null, polar: 'day' });
    expect(sunDay(new Date('2026-12-21T12:00:00Z'), polar)).toEqual({ rise: null, set: null, polar: 'night' });
  });
});

describe('parsePlace', () => {
  it('t03_reads_a_place_and_refuses_the_rest', () => {
    expect(parsePlace('48.85,2.35')).toEqual(SAMPLE);
    expect(parsePlace(' 48.85 , 2.35 ')).toEqual(SAMPLE);
    expect(parsePlace('-33.9,151.2')).toEqual({ latitude: -33.9, longitude: 151.2 });
    for (const bad of ['', null, '91,0', '0,181', 'a,b', '1,2,3', '1']) expect(parsePlace(bad), String(bad)).toBeNull();
  });
});
