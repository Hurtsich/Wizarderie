import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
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

describe('Home: what a validation leads to, how a request opens, a first day', () => {
  beforeEach(() => setStoredToken('user-token'));
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  const alone: HomeData = { ...home, lead_present: false };

  /** The home page, and card 10 as the server has it after the move: `after` of the card, `why` of it. */
  function stubAfter(
    after: Record<string, unknown>,
    why: Record<string, unknown>,
    refusal?: string,
    runs: unknown[] = [],
  ) {
    stub(alone);
    const base = fetch;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        if (url.endsWith('/api/cards/10/move')) {
          return refusal
            ? new Response(JSON.stringify({ error: { status: 409, code: 'conflict', message: refusal } }), { status: 409 })
            : new Response(JSON.stringify({ id: 10, status: 'done' }));
        }
        if (url.endsWith('/api/cards/10/runs')) return new Response(JSON.stringify(runs));
        if (url.endsWith('/api/cards/10/why')) return new Response(JSON.stringify({ why, sentence: 'x' }));
        if (url.endsWith('/api/cards/10')) {
          return new Response(JSON.stringify({ id: 10, title: 'Mine to validate', status: 'done', ...after }));
        }
        return base(input, init);
      }),
    );
  }

  async function validated() {
    show();
    await screen.findByText(/Mine to validate/);
    const region = document.querySelector('[data-validated]') as HTMLElement;
    // A live region is read only when it is there before its words.
    expect(region.getAttribute('role')).toBe('status');
    expect(region.textContent).toBe('');
    fireEvent.click(document.querySelector('[data-validate-card="10"]') as HTMLElement);
    return region;
  }

  it('says the merge is under way, with the way to the card', async () => {
    stubAfter({ merged_sha: null }, { code: 'running', kind: 'merge', who: 'merge', since: 1, run: 4 });
    const region = await validated();
    await waitFor(() => expect(region.textContent).toContain('Merge in progress'));
    const link = within(region).getByRole('link', { name: /Mine to validate/ });
    expect(link.getAttribute('href')).toBe('/board?card=10');
    await waitFor(() => expect(document.activeElement).toBe(link));
  });

  it('says it was merged, or why it came back', async () => {
    stubAfter({ merged_sha: 'abc123' }, { code: 'merged', sha: 'abc123' });
    let region = await validated();
    await waitFor(() => expect(region.textContent).toContain('Merged.'));

    cleanup();
    vi.unstubAllGlobals();
    stubAfter({ status: 'in_progress', returned_cause: 'verify_failed' }, { code: 'will_launch', kind: 'work' });
    region = await validated();
    await waitFor(() =>
      expect(region.textContent).toContain('Sent back: the project\'s check failed.'),
    );
  });

  it('says it is validated when something else holds the merge', async () => {
    stubAfter({ merged_sha: null }, { code: 'paused' });
    const region = await validated();
    await waitFor(() =>
      expect(region.textContent).toContain('Validated, not merged yet. Waits: dispatching is paused.'),
    );
  });

  it('still says why it came back once its author has handed it over again', async () => {
    // The server drops the card's cause when it goes back to review: the failed merge run keeps it.
    stubAfter(
      { status: 'review', merged_sha: null },
      { code: 'awaiting_validation', by: 'qc-1' },
      undefined,
      [
        { id: 3, kind: 'merge', outcome: 'failed', cause: 'verify_failed' },
        { id: 4, kind: 'work', outcome: 'succeeded', cause: 'delivered' },
      ],
    );
    const region = await validated();
    await waitFor(() =>
      expect(region.textContent).toContain('Sent back: the project\'s check failed.'),
    );
  });

  it('never says it is still validating a card that left the validation', async () => {
    stubAfter({ status: 'todo', merged_sha: null }, { code: 'paused' });
    const region = await validated();
    await waitFor(() =>
      expect(region.textContent).toContain('No longer validated. Waits: dispatching is paused.'),
    );
  });

  it('never reads what the card was before the move was answered', async () => {
    stub(alone);
    const base = fetch;
    let moved = false;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        if (url.endsWith('/api/cards/10/move')) {
          await new Promise((done) => setTimeout(done, 50));
          moved = true;
          return new Response(JSON.stringify({ id: 10, status: 'done' }));
        }
        // The reads that follow the answer are slow: until they land, the page holds the old ones.
        const after = moved;
        if (after) await new Promise((done) => setTimeout(done, 100));
        if (url.endsWith('/api/cards/10/runs')) {
          return new Response(JSON.stringify([{ id: 3, kind: 'merge', outcome: 'failed', cause: 'verify_failed' }]));
        }
        if (url.endsWith('/api/cards/10/why')) {
          const why = after
            ? { code: 'running', kind: 'merge', who: 'merge', since: 1, run: 4 }
            : { code: 'awaiting_validation', by: 'qc-1' };
          return new Response(JSON.stringify({ why, sentence: 'x' }));
        }
        if (url.endsWith('/api/cards/10')) {
          const status = after ? 'done' : 'review';
          return new Response(JSON.stringify({ id: 10, title: 'Mine to validate', status }));
        }
        return base(input, init);
      }),
    );
    const region = await validated();
    const said: string[] = [];
    const watch = new MutationObserver(() => said.push(region.textContent ?? ''));
    watch.observe(region, { childList: true, subtree: true, characterData: true });
    await waitFor(() => expect(region.textContent).toContain('Merge in progress'));
    watch.disconnect();
    expect(said.filter((s) => /No longer validated|Sent back|not merged yet/.test(s))).toEqual([]);
  });

  it('says a refused validation', async () => {
    stubAfter({}, { code: 'paused' }, 'the card has no commit to merge');
    const region = await validated();
    await waitFor(() => expect(region.textContent).toContain('the card has no commit to merge'));
    expect(region.textContent).toContain('Not validated');
  });

  it('shows that a request opens, to the user who answers it', async () => {
    stub(home);
    show();
    const link = await screen.findByRole('link', { name: /Is it right\?/ });
    expect(link.getAttribute('href')).toBe('/requests/7');
    expect(link.querySelector('[data-answer-action]')?.textContent).toBe('Answer');
    cleanup();
    stub(home);
    show({ type: 'lead' });
    await screen.findByRole('link', { name: /Is it right\?/ });
    expect(document.querySelector('[data-answer-action]')).toBeNull();
  });

  const nothing: HomeData = {
    ...home,
    count: 0,
    awaiting: { requests: [], validations: [], reviews: [], gestures: [], stopped: [], mentions: [] },
  };

  function stubBoard(cards: unknown[], projects: unknown[]) {
    stub(nothing);
    const base = fetch;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        if (url.endsWith('/api/cards')) return new Response(JSON.stringify(cards));
        if (url.endsWith('/api/projects')) return new Response(JSON.stringify(projects));
        return base(input, init);
      }),
    );
  }

  const project = { id: 1, slug: 'demo', name: 'Demo', repo: '/r/demo', archived_at: null };

  it('offers the first card on a board that holds none, and keeps the empty blocks quiet', async () => {
    stubBoard([], [project]);
    show();
    fireEvent.click(await screen.findByRole('button', { name: 'Create a card' }));
    expect(screen.getByRole('dialog').textContent).toContain('Demo');
    for (const block of ['answers', 'notes', 'sessions']) {
      expect(document.querySelector(`[data-block="${block}"]`)?.getAttribute('data-quiet'), block).toBe('true');
    }

    cleanup();
    stubBoard([], []);
    show();
    const link = await screen.findByRole('link', { name: 'Create a project' });
    expect(link.getAttribute('href')).toBe('/projects');

    cleanup();
    stubBoard([{ id: 1 }], [project]);
    show();
    await screen.findByText('Nothing waits for you');
    await waitFor(() => expect(document.querySelector('[data-block="logbook"]')).not.toBeNull());
    expect(screen.queryByRole('button', { name: 'Create a card' })).toBeNull();
  });
});
