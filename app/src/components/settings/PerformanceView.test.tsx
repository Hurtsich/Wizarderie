import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Performance, Stats } from '../../api/types';
import { setLocale } from '../../i18n';
import { setStoredToken } from '../../shell/browser';
import { PerformanceView } from './PerformanceView';

const DAY = 86_400_000;
const NO_CARD: Stats = { count: 0 };
const stats = (count: number, median: number, p90: number, max: number): Stats => ({
  count,
  median_secs: median,
  p90_secs: p90,
  max_secs: max,
});

const localMidnight = (ms: number): number => {
  const offsetMs = -new Date().getTimezoneOffset() * 60_000;
  return Math.floor((ms + offsetMs) / DAY) * DAY - offsetMs;
};

function perf(truncated: boolean, over: Partial<Performance> = {}, days = 30): Performance {
  const to = 1_700_000_000_000;
  const today = localMidnight(to);
  return {
    from: today - (days - 1) * DAY,
    to,
    truncated,
    cycle: stats(4, 3600, 7200, 86_400),
    review_wait: stats(3, 120, 600, 900),
    validation_wait: NO_CARD,
    merge_wait: stats(4, 30, 45, 50),
    answer_wait: stats(2, 600, 900, 1000),
    merged_per_day: [{ day: today, count: 3 }],
    runs: [{ kind: 'work', harness: 'fake', role: 'worker', stats: stats(5, 60, 120, 300) }],
    ...over,
  };
}

describe('PerformanceView', () => {
  let asked: string[];
  let body: Performance;
  beforeEach(() => {
    setStoredToken('user-token');
    asked = [];
    body = perf(false);
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        asked.push(String(input));
        return new Response(JSON.stringify(body), { status: 200 });
      }),
    );
  });
  afterEach(() => {
    cleanup();
    setLocale('en');
    vi.unstubAllGlobals();
  });

  const show = () =>
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <PerformanceView />
      </QueryClientProvider>,
    );
  const figure = (name: string) => document.querySelector<HTMLElement>(`[data-figure="${name}"]`)!;

  it('t03_the_five_figures_with_their_counts_and_a_dash_for_none', async () => {
    show();
    await waitFor(() => expect(figure('cycle')).not.toBeNull());
    expect(within(figure('cycle')).getByText('1 h · nine in ten under 2 h · longest 1 d')).toBeTruthy();
    expect(within(figure('cycle')).getByText('4 counted')).toBeTruthy();
    expect(within(figure('review_wait')).getByText('3 counted')).toBeTruthy();
    expect(within(figure('merge_wait')).getByText('4 counted')).toBeTruthy();
    expect(within(figure('answer_wait')).getByText('2 counted')).toBeTruthy();
    // A figure with no card is a dash, and says none were counted.
    expect(within(figure('validation_wait')).getByText('—')).toBeTruthy();
    expect(within(figure('validation_wait')).getByText('0 counted')).toBeTruthy();
    expect(document.querySelectorAll('[data-figure]')).toHaveLength(5);
    expect(screen.queryByRole('note')).toBeNull();
    // The runs table and the bars.
    expect(screen.getByRole('cell', { name: 'worker' })).toBeTruthy();
    const bars = document.querySelectorAll<HTMLElement>('[data-day-bar]');
    expect(bars).toHaveLength(30);
    expect(bars[29].dataset.current).toBe('true');
    expect(bars[29].title).toContain('in progress');
    expect(document.querySelector('[data-day-note]')?.textContent).toMatch(/Local days · .* in progress/);
  });

  it('t03_seven_days_draws_seven_bars_and_midnight_boundary_does_not_add_tomorrow', async () => {
    const to = 1_700_000_000_000;
    const today = localMidnight(to);
    body = perf(false, { to: today + DAY }, 7);
    show();
    await waitFor(() => expect(document.querySelector('[data-day-bars]')).not.toBeNull());
    const bars = document.querySelectorAll<HTMLElement>('[data-day-bar]');
    expect(bars).toHaveLength(7);
    expect(bars[6].dataset.current).toBe('true');
  });

  it('t03_a_cut_read_says_so_at_the_head', async () => {
    body = perf(true);
    show();
    expect((await screen.findByRole('note')).textContent).toMatch(/newest/);
  });

  it('t03_the_period_choice_asks_the_route_again', async () => {
    show();
    await waitFor(() => expect(asked).toHaveLength(1));
    expect(asked[0]).toContain('/api/ops/performance?days=30');
    fireEvent.click(screen.getByRole('button', { name: '90 d' }));
    await waitFor(() => expect(asked.some((u) => u.includes('days=90'))).toBe(true));
    expect(screen.getByRole('button', { name: '90 d' }).getAttribute('aria-pressed')).toBe('true');
  });

  it('t03_no_run_says_so', async () => {
    body = perf(false, { runs: [] });
    show();
    expect(await screen.findByText('No run ended in this period.')).toBeTruthy();
  });

  it('t03_singular_count_and_bar_unit_in_en_and_fr', async () => {
    const to = 1_700_000_000_000;
    const today = localMidnight(to);
    body = perf(false, {
      cycle: stats(1, 60, 60, 60),
      merged_per_day: [{ day: today, count: 1 }],
    }, 7);
    setLocale('fr');
    show();
    await waitFor(() => expect(figure('cycle')).not.toBeNull());
    expect(within(figure('cycle')).getByText('1 comptée')).toBeTruthy();
    expect(within(figure('validation_wait')).getByText('0 comptée')).toBeTruthy();
    expect(document.querySelectorAll<HTMLElement>('[data-day-bar]')[6].title).toContain(' : 1 carte fusionnée');
    cleanup();

    setLocale('en');
    show();
    await waitFor(() => expect(figure('cycle')).not.toBeNull());
    expect(within(figure('cycle')).getByText('1 counted')).toBeTruthy();
    expect(document.querySelectorAll<HTMLElement>('[data-day-bar]')[6].title).toContain(': 1 card merged');
  });
});
