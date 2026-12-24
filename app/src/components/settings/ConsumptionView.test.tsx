import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Consumption, UsageSum } from '../../api/types';
import { setStoredToken } from '../../shell/browser';
import { ConsumptionView } from './ConsumptionView';

const DAY = 86_400_000;
const TO = 1_700_000_000_000;
const sum = (over: Partial<UsageSum> = {}): UsageSum => ({
  input_tokens: 1000,
  output_tokens: 500,
  cache_read_tokens: 2_000_000,
  cache_write_tokens: 300,
  cost_usd: null,
  runs: 2,
  runs_without_cost: 2,
  ...over,
});

const localMidnight = (ms: number): number => {
  const offsetMs = -new Date().getTimezoneOffset() * 60_000;
  return Math.floor((ms + offsetMs) / DAY) * DAY - offsetMs;
};

function data(over: Partial<Consumption> = {}, days = 7): Consumption {
  const day = localMidnight(TO);
  return {
    from: day - (days - 1) * DAY,
    to: TO,
    truncated: false,
    harnesses: [
      { harness: 'alpha', total: sum({ cost_usd: 0.42, runs_without_cost: 0 }), windows: [] },
      {
        harness: 'beta',
        total: sum(),
        windows: [{ harness: 'beta', name: 'five_hour', read_at: TO, used: 0.416, reset_at: Date.now() + 3 * 3_600_000 - 30_000, source: 'status_command' } as never],
      },
      { harness: 'idle', total: sum({ runs: 0, runs_without_cost: 0 }), windows: [] },
    ],
    rows: [
      { day, harness: 'alpha', role: 'worker', sum: sum({ cost_usd: 0.42, runs_without_cost: 0 }) },
      { day, harness: 'beta', role: 'worker', sum: sum() },
    ],
    ...over,
  };
}

describe('ConsumptionView', () => {
  let asked: string[];
  let body: Consumption;
  beforeEach(() => {
    setStoredToken('user-token');
    asked = [];
    body = data();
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
    vi.unstubAllGlobals();
  });

  const show = () =>
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <ConsumptionView />
      </QueryClientProvider>,
    );
  const block = (h: string) => document.querySelector<HTMLElement>(`[data-harness="${h}"]`)!;

  it('t01_a_cost_given_and_a_cost_not_given_and_an_idle_harness_not_drawn', async () => {
    show();
    await waitFor(() => expect(block('alpha')).not.toBeNull());
    expect(within(block('alpha')).getByText('Cost: $0.42')).toBeTruthy();
    expect(within(block('beta')).getByText('Cost: unknown')).toBeTruthy();
    expect(within(block('alpha')).getByText('Cache read 2.0 M')).toBeTruthy();
    expect(within(block('beta')).getByText('five_hour: 42 %, resets in 2 h 59')).toBeTruthy();
    expect(block('idle')).toBeNull();
    expect(screen.queryByRole('note')).toBeNull();
  });

  it('t01_a_sum_that_lacks_two_runs_says_at_least', async () => {
    body = data({
      harnesses: [
        { harness: 'alpha', total: sum({ runs: 5, cost_usd: 1.2, runs_without_cost: 2 }), windows: [] },
      ],
    });
    show();
    await waitFor(() => expect(block('alpha')).not.toBeNull());
    expect(within(block('alpha')).getByText('Cost: at least $1.20')).toBeTruthy();
    expect(within(block('alpha')).getByText('2 without a cost')).toBeTruthy();
  });

  it('t01_the_period_choice_asks_the_route_again', async () => {
    show();
    await waitFor(() => expect(asked).toHaveLength(1));
    expect(asked[0]).toContain('/api/ops/consumption?days=7');
    fireEvent.click(screen.getByRole('button', { name: '30 d' }));
    await waitFor(() => expect(asked.some((u) => u.includes('days=30'))).toBe(true));
  });

  it('t01_no_run_at_all_says_so_and_draws_no_bars', async () => {
    body = data({ harnesses: [], rows: [] });
    show();
    expect(await screen.findByText('No run in this period.')).toBeTruthy();
    expect(document.querySelector('[data-day-bars]')).toBeNull();
  });

  it('t01_a_cut_read_shows_its_sentence', async () => {
    body = data({ truncated: true });
    show();
    expect((await screen.findByRole('note')).textContent).toMatch(/newest runs only/);
  });

  it('t01_the_days_are_bars_of_tokens_and_the_table_is_by_role', async () => {
    show();
    await waitFor(() => expect(document.querySelector('[data-day-bars]')).not.toBeNull());
    const bars = document.querySelectorAll<HTMLElement>('[data-day-bar]');
    expect(bars).toHaveLength(7);
    expect(bars[6].dataset.current).toBe('true');
    expect(bars[6].title).toContain('in progress');
    expect(bars[0].dataset.current).toBeUndefined();
    expect(document.querySelector('[data-day-note]')?.textContent).toMatch(/Local days · .* in progress/);
    const table = screen.getByRole('table');
    // Two harnesses, one role each: two rows and the header.
    expect(within(table).getAllByRole('row')).toHaveLength(3);
  });

  it('t01_thirty_days_draws_thirty_bars_and_one_day_draws_one', async () => {
    body = data({}, 30);
    show();
    await waitFor(() => expect(document.querySelector('[data-day-bars]')).not.toBeNull());
    const bars30 = document.querySelectorAll<HTMLElement>('[data-day-bar]');
    expect(bars30).toHaveLength(30);
    expect(bars30[29].dataset.current).toBe('true');
    cleanup();

    body = data({}, 1);
    show();
    await waitFor(() => expect(document.querySelector('[data-day-bars]')).not.toBeNull());
    const bars1 = document.querySelectorAll<HTMLElement>('[data-day-bar]');
    expect(bars1).toHaveLength(1);
    expect(bars1[0].dataset.current).toBe('true');
  });

  it('t01_a_to_at_midnight_does_not_add_tomorrow', async () => {
    const today = localMidnight(TO);
    body = data({ from: today - 6 * DAY, to: today + DAY });
    show();
    await waitFor(() => expect(document.querySelector('[data-day-bars]')).not.toBeNull());
    expect(document.querySelectorAll('[data-day-bar]')).toHaveLength(7);
  });
});
