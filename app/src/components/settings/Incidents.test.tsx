import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Incidents as IncidentsData, Run } from '../../api/types';
import { setLocale } from '../../i18n';
import { Incidents } from './Incidents';

beforeEach(() => {
  setLocale('en');
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderIncidents(
  data: IncidentsData,
  canEdit: boolean,
  cardRunsByCard: Record<number, Run[]> = {},
) {
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = typeof input === 'string' ? input : input.toString();
    if (url.endsWith('/api/ops/incidents')) {
      return new Response(JSON.stringify(data), { status: 200 });
    }
    const runsMatch = url.match(/\/api\/cards\/(\d+)\/runs$/);
    if (runsMatch) {
      const cardId = Number(runsMatch[1]);
      return new Response(JSON.stringify(cardRunsByCard[cardId] ?? []), { status: 200 });
    }
    if (url.includes('/api/cards/7/relaunch') && init?.method === 'POST') {
      return new Response(JSON.stringify({ id: 7 }), { status: 200 });
    }
    return new Response('{}', { status: 404 });
  });
  vi.stubGlobal('fetch', fetchMock);

  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const result = render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <Incidents canEdit={canEdit} />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return { ...result, fetchMock };
}

const THREE_OPEN: IncidentsData = {
  open: [
    // Backend returns table order (run_failed first, sandbox_unavailable last).
    {
      kind: 'run_failed',
      card: 7,
      run: 10,
      cause: 'no_delivery',
      since: Date.now() - 120_000,
      why: { code: 'already_ran', run: 10, cause: 'no_delivery' },
    },
    {
      kind: 'harness_unavailable',
      harness: 'claude-code',
      detail: 'not logged in',
    },
    {
      kind: 'sandbox_unavailable',
      detail: 'bwrap failed',
    },
  ],
  recent: [
    {
      id: 20,
      card: 7,
      kind: 'work',
      entry_seq: 1,
      started_at: Date.now() - 300_000,
      ended_at: Date.now() - 240_000,
      cause: 'harness_error',
      trial: false,
    },
    {
      id: 10,
      card: 7,
      kind: 'work',
      entry_seq: 1,
      started_at: Date.now() - 600_000,
      ended_at: Date.now() - 540_000,
      cause: 'no_delivery',
      trial: false,
    },
  ],
};

describe('Incidents', () => {
  it('t02_orders_by_gravity_shows_relaunch_only_for_user_and_marks_lately_runs', async () => {
    const { container, fetchMock } = renderIncidents(THREE_OPEN, true);

    await waitFor(() => {
      const items = container.querySelectorAll('[data-incident-kind]');
      expect(items).toHaveLength(3);
    });

    const kinds = Array.from(container.querySelectorAll('[data-incident-kind]')).map((el) =>
      el.getAttribute('data-incident-kind'),
    );
    expect(kinds).toEqual(['sandbox_unavailable', 'harness_unavailable', 'run_failed']);

    // User sees Relaunch and clicking it calls POST /api/cards/7/relaunch.
    const relaunchBtn = screen.getByRole('button', { name: 'Relaunch' });
    fireEvent.click(relaunchBtn);
    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalledWith(
        expect.stringMatching(/\/api\/cards\/7\/relaunch$/),
        expect.objectContaining({ method: 'POST' }),
      );
    });

    // Lately lists two runs and marks the older one whose card ran again.
    const recentItems = container.querySelectorAll('[data-recent-run]');
    expect(recentItems).toHaveLength(2);
    expect(recentItems[0].querySelector('[data-ran-again="true"]')).toBeNull();
    expect(recentItems[1].querySelector('[data-ran-again="true"]')).not.toBeNull();
  });

  it('t02_lead_sees_no_relaunch_button_and_empty_state_shows_sentence', async () => {
    renderIncidents(THREE_OPEN, false);
    await waitFor(() => expect(screen.getByText('Card run failed')).toBeTruthy());
    expect(screen.queryByRole('button', { name: 'Relaunch' })).toBeNull();

    cleanup();
    renderIncidents({ open: [], recent: [] }, true);
    await waitFor(() => expect(screen.getByTestId('incidents-empty')).toBeTruthy());
    expect(screen.getByTestId('incidents-empty').textContent).toBe('No open incidents.');
  });

  it('t02_marks_lately_run_when_a_newer_card_run_succeeded', async () => {
    const now = Date.now();
    const failedOnly: IncidentsData = {
      open: [],
      recent: [
        {
          id: 10,
          card: 7,
          kind: 'work',
          entry_seq: 1,
          started_at: now - 600_000,
          ended_at: now - 540_000,
          cause: 'no_delivery',
          trial: false,
        },
      ],
    };
    const emptyUsage = {
      input_tokens: 0,
      output_tokens: 0,
      cache_read_tokens: 0,
      cache_write_tokens: 0,
    };
    const runs: Run[] = [
      {
        id: 25,
        card_id: 7,
        kind: 'work',
        entry_seq: 2,
        started_at: now - 120_000,
        ended_at: now - 60_000,
        outcome: 'succeeded',
        sandboxed: true,
        trial: false,
        usage: emptyUsage,
      },
      {
        id: 10,
        card_id: 7,
        kind: 'work',
        entry_seq: 1,
        started_at: now - 600_000,
        ended_at: now - 540_000,
        outcome: 'failed',
        cause: 'no_delivery',
        sandboxed: true,
        trial: false,
        usage: emptyUsage,
      },
    ];

    const { container } = renderIncidents(failedOnly, true, { 7: runs });
    await waitFor(() => {
      const row = container.querySelector('[data-recent-run="10"]');
      expect(row).not.toBeNull();
      expect(row!.querySelector('[data-ran-again="true"]')).not.toBeNull();
    });
  });
});
