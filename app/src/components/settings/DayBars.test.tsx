import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { DayBars, utcDays } from './DayBars';

const DAY = 86_400_000;
const week = Array.from({ length: 7 }, (_, i) => ({
  day: 1_700_000_000_000 - (1_700_000_000_000 % DAY) + i * DAY,
  value: [0, 10, 40, 20, 5, 0, 30][i],
  label: `day ${i + 1}`,
}));

afterEach(cleanup);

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

  it('t02_the_days_between_two_instants_are_whole_utc_days', () => {
    expect(utcDays(DAY * 10 + 5, DAY * 12 + 9)).toEqual([DAY * 10, DAY * 11, DAY * 12]);
  });
});
