import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, render, screen, within } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Actor, Home as HomeData, SetupState } from '../api/types';
import { setStoredToken } from '../shell/browser';
import { Home } from './Home';

const line = (id: number, title: string) => ({
  id,
  title,
  since: 1_700_000_000_000,
  status: 'review' as const,
});

export const home: HomeData = {
  count: 3,
  last_event: 5,
  answers: [],
  sessions: [],
  lead_present: true,
  awaiting: {
    requests: [
      {
        id: 7,
        kind: 'validation',
        card_id: 2,
        text: 'Is it right?',
        asked_by: 'lead',
        asked_at: 1_700_000_000_000,
        form: {},
        run_id: null,
      } as unknown as HomeData['awaiting']['requests'][number],
    ],
    validations: [
      {
        approved_by: 'user',
        card: line(10, 'Mine to validate'),
        lead_validates: false,
      },
      {
        approved_by: 'qc-1',
        card: line(11, 'Lead validates this'),
        lead_validates: true,
      },
    ],
    reviews: [line(12, 'To read')],
    gestures: [],
    stopped: [],
    mentions: [],
  },
};

function stub(data: HomeData, setup?: SetupState) {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes('/api/stream'))
        return new Response(new ReadableStream({ start() {} }), {
          status: 200,
        });
      if (url.includes('/api/setup') && setup)
        return new Response(JSON.stringify(setup), { status: 200 });
      if (url.includes('/api/home')) return new Response(JSON.stringify(data), { status: 200 });
      if (url.includes('/api/logbook'))
        return new Response(
          JSON.stringify({
            from: 0,
            to: 1,
            spans: [],
            marks: [],
            truncated: false,
          }),
          { status: 200 },
        );
      if (url.includes('/api/dispatcher'))
        return new Response(
          JSON.stringify({
            lead: { present: true, armed: false, pending: 0 },
            harnesses: [],
          }),
          { status: 200 },
        );
      return new Response(JSON.stringify([]), { status: 200 });
    }),
  );
}

function show(actor: Actor = { type: 'human' }) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <Home actor={actor} />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe('Home', () => {
  beforeEach(() => setStoredToken('user-token'));
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t01_the_first_line_counts_and_the_blocks_follow_the_order_given', async () => {
    stub(home);
    const { container } = show();
    expect(await screen.findByText('3 things wait for you')).toBeTruthy();
    const order = [...container.querySelectorAll('[data-block]')].map((b) =>
      b.getAttribute('data-block'),
    );
    expect(order.slice(0, 4)).toEqual(['requests', 'validations', 'reviews', 'lead-validates']);
    // An empty block is absent.
    expect(container.querySelector('[data-block="gestures"]')).toBeNull();
    expect(container.querySelector('[data-block="mentions"]')).toBeNull();
    // The card the lead validates is apart; the other is among the user's.
    const mine = container.querySelector('[data-block="validations"]') as HTMLElement;
    expect(within(mine).getByText(/Mine to validate/)).toBeTruthy();
    expect(within(mine).queryByText(/Lead validates this/)).toBeNull();
    const apart = container.querySelector('[data-block="lead-validates"]') as HTMLElement;
    expect(within(apart).getByText(/Lead validates this/)).toBeTruthy();
  });

  it('t01_nothing_waiting_says_so', async () => {
    stub({
      ...home,
      count: 0,
      awaiting: {
        requests: [],
        validations: [],
        reviews: [],
        gestures: [],
        stopped: [],
        mentions: [],
      },
    });
    show();
    expect(await screen.findByText('Nothing waits for you')).toBeTruthy();
  });

  it('t02_setup_block_is_first_when_incomplete_absent_when_complete_and_hidden_from_lead', async () => {
    const incomplete: SetupState = {
      complete: false,
      steps: [{ id: 'project', done: false, detail: 'no project yet', commands: ['wzdr init'] }],
    };
    stub(home, incomplete);
    const { container } = show({ type: 'human' });
    await screen.findByText('3 things wait for you');
    expect(await screen.findByText('wzdr init')).toBeTruthy();
    const order = [...container.querySelectorAll('[data-block]')].map((b) =>
      b.getAttribute('data-block'),
    );
    expect(order[0]).toBe('setup');
    expect(order.slice(1, 5)).toEqual(['requests', 'validations', 'reviews', 'lead-validates']);

    cleanup();
    stub(home, {
      complete: true,
      steps: [{ id: 'project', done: true, detail: '1 project(s)', commands: [] }],
    });
    const completeView = show({ type: 'human' });
    await screen.findByText('3 things wait for you');
    expect(completeView.container.querySelector('[data-block="setup"]')).toBeNull();

    cleanup();
    stub(home, incomplete);
    const leadView = show({ type: 'lead' });
    await screen.findByText('3 things wait for you');
    expect(leadView.container.querySelector('[data-block="setup"]')).toBeNull();
  });
});
