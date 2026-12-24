import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { setLocale } from '../../i18n';
import { DayBars, dayLabel, localDays } from './DayBars';

const DAY = 86_400_000;
const week = Array.from({ length: 7 }, (_, i) => ({
  day: 1_700_000_000_000 - (1_700_000_000_000 % DAY) + i * DAY,
  value: [0, 10, 40, 20, 5, 0, 30][i],
  label: `day ${i + 1}`,
}));

afterEach(() => {
  cleanup();
  setLocale('en');
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('DayBars', () => {
  it('t02_seven_days_one_empty_seven_bars_the_tallest_is_the_scale_and_every_colour_a_token', () => {
    render(<DayBars days={week} unit="tokens" />);
    const bars = document.querySelectorAll('[data-day-bar]');
    expect(bars).toHaveLength(7);
    for (const [i, bar] of [...bars].entries()) {
      // Each bar says its figure to assistive technology.
      expect(bar.querySelector('.sr-only')?.textContent).toBe(`day ${i + 1}: ${week[i].value} tokens`);
    }
    expect(screen.getAllByText(/day 3: 40 tokens/).length).toBeGreaterThan(0);
    const heights = [...document.querySelectorAll<HTMLElement>('[data-bar-fill]')].map((el) => el.style.height);
    expect(heights[2]).toBe('100%'); // the tallest is the scale
    expect(heights[1]).toBe('25%');
    expect(heights[0]).toBe('2px'); // an empty day is a thin mark, not a missing bar
    for (const el of document.querySelectorAll<HTMLElement>('[data-bar-fill], [data-day-bars] span')) {
      for (const colour of [el.style.backgroundColor, el.style.color, el.style.border]) {
        if (colour) expect(colour, colour).toMatch(/^var\(--wz-[a-z-]+\)|1px solid var\(--wz-/);
      }
    }
  });

  it('t02_a_board_with_nothing_draws_flat_bars_without_dividing_by_zero', () => {
    render(<DayBars days={week.map((d) => ({ ...d, value: 0 }))} unit="tokens" />);
    expect([...document.querySelectorAll<HTMLElement>('[data-bar-fill]')].map((e) => e.style.height)).toEqual(
      Array(7).fill('2px'),
    );
  });

  it('t02_the_days_between_two_instants_follow_the_requested_offset', () => {
    expect(localDays(DAY * 10 + 5, DAY * 12 + 9, 0)).toEqual([DAY * 10, DAY * 11, DAY * 12]);
    // With Paris winter (+60 min), 23:30 UTC on day 10 is already 00:30 local on day 11.
    const hour = 3_600_000;
    expect(localDays(DAY * 10 + 23 * hour + 1_800_000, DAY * 11 + hour, 60)).toEqual([DAY * 11 - hour]);
  });

  it('t02_day_labels_match_the_bucket_offset_across_a_dst_boundary', () => {
    // Viewed in Paris summer (+120 min) on 2027-04-15, buckets before the spring change sit at 22:00Z
    // the evening before (still CET +60 min in the browser's historical zone).
    const mar20 = Date.parse('2027-03-19T22:00:00Z');
    const mar27 = Date.parse('2027-03-26T22:00:00Z');
    const apr15 = Date.parse('2027-04-14T22:00:00Z');
    setLocale('en');
    expect([mar20, mar27, apr15].map((day) => dayLabel(day, 120))).toEqual(['Mar 20', 'Mar 27', 'Apr 15']);
    setLocale('fr');
    expect(dayLabel(mar20, 120)).toMatch(/20\s*mars/);
  });

  it('t02_values_follow_the_page_locale_not_the_browser_locale', () => {
    vi.spyOn(navigator, 'language', 'get').mockReturnValue('en-US');
    setLocale('fr');
    render(<DayBars days={[{ day: DAY * 10, value: 421_000, label: '14 nov.', current: true }]} unit="jetons" />);
    const bar = document.querySelector<HTMLElement>('[data-day-bar]')!;
    expect(bar.dataset.current).toBe('true');
    const expectedFr = `14 nov. (en cours) : ${(421_000).toLocaleString('fr')} jetons`;
    expect(bar.querySelector('.sr-only')?.textContent).toBe(expectedFr);
    expect(bar.title).toBe(expectedFr);
    cleanup();

    vi.spyOn(navigator, 'language', 'get').mockReturnValue('fr-FR');
    setLocale('en');
    render(<DayBars days={[{ day: DAY * 10, value: 421_000, label: 'Nov 14', current: true }]} unit="tokens" />);
    const barEn = document.querySelector<HTMLElement>('[data-day-bar]')!;
    const expectedEn = `Nov 14 (in progress): ${(421_000).toLocaleString('en')} tokens`;
    expect(barEn.querySelector('.sr-only')?.textContent).toBe(expectedEn);
    expect(barEn.title).toBe(expectedEn);
  });

  it('t02_unit_pluralization_follows_count_and_locale', () => {
    const sample = [0, 1, 2].map((value, i) => ({
      day: DAY * (10 + i),
      value,
      label: `d${i}`,
    }));
    setLocale('fr');
    render(<DayBars days={sample} unit={{ one: 'carte fusionnée', many: 'cartes fusionnées' }} />);
    const frTitles = [...document.querySelectorAll<HTMLElement>('[data-day-bar]')].map((el) => el.title);
    expect(frTitles).toEqual([
      'd0 : 0 carte fusionnée',
      'd1 : 1 carte fusionnée',
      'd2 : 2 cartes fusionnées',
    ]);
    cleanup();

    setLocale('en');
    render(<DayBars days={sample} unit={{ one: 'card merged', many: 'cards merged' }} />);
    const enTitles = [...document.querySelectorAll<HTMLElement>('[data-day-bar]')].map((el) => el.title);
    expect(enTitles).toEqual([
      'd0: 0 cards merged',
      'd1: 1 card merged',
      'd2: 2 cards merged',
    ]);
  });
});
