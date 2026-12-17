import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, useLocation } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Card, DispatcherStatus, Project } from '../api/types';
import { setStoredToken } from '../shell/browser';
import { Board } from './Board';

const project: Project = {
  id: 1,
  slug: 'demo',
  name: 'Demo',
  repo: '/tmp/demo',
  main_branch: 'main',
  verify_cmd: null,
  created_at: 1_700_000_000_000,
  archived_at: null,
  description: '',
  status: 'active',
  spec_version: 0,
  builds_on: [],
  used_by: [],
};

const cardInBacklog: Card = {
  id: 4,
  project_id: 1,
  parent_id: null,
  title: 'Move me',
  description: '',
  status: 'backlog',
  position: 1024,
  priority: 'medium',
  assignee: null,
  reviewer: null,
  review_state: null,
  reviewed_by: null,
  reviewed_harness: null,
  approved_sha: null,
  validated_by: null,
  validated_at: null,
  validated_sha: null,
  delegated: false,
  returned_cause: null,
  frozen: null,
  proposal: null,
  entry_seq: 1,
  entered_at: 1_700_000_000_000,
  rework_rounds: 0,
  merged_sha: null,
  merged_at: null,
  created_by: 'user',
  created_at: 1_700_000_000_000,
  updated_at: 1_700_000_000_000,
  archived_at: null,
};

const dispatcherStatus: DispatcherStatus = {
  paused: false,
  max_runs: 3,
  running: 0,
  harnesses: [],
  sandbox: { backend: 'bubblewrap', ok: true, detail: 'ready' },
  lead: { present: false, armed: false, pending: 0 },
};

describe('Board drag-and-drop error recovery', () => {
  beforeEach(() => {
    setStoredToken('user-token');
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input);
        const method = init?.method ?? 'GET';
        if (url.includes('/api/stream')) {
          return new Response(new ReadableStream({ start() {} }), { status: 200 });
        }
        if (url.includes('/api/projects')) {
          return new Response(JSON.stringify([project]), { status: 200 });
        }
        if (url.includes('/api/cards/4/move') && method === 'POST') {
          return new Response(
            JSON.stringify({
              error: {
                status: 409,
                code: 'conflict',
                message: 'card 4 is frozen by lead: thaw it first',
              },
            }),
            { status: 409, headers: { 'Content-Type': 'application/json' } },
          );
        }
        if (url.includes('/api/cards')) {
          return new Response(JSON.stringify([cardInBacklog]), { status: 200 });
        }
        if (url.includes('/api/dispatcher')) {
          return new Response(JSON.stringify(dispatcherStatus), { status: 200 });
        }
        if (url.includes('/api/settings')) {
          return new Response(
            JSON.stringify({
              delegation: true,
              cross_harness: 'prefer',
              max_runs: 3,
              paused: false,
              run_max_secs: 10800,
              verify_max_secs: 3600,
              keep_days: 30,
              lead_project: null,
              ui_language: null,
            }),
            { status: 200 },
          );
        }
        return new Response(JSON.stringify([]), { status: 200 });
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t03_refused_move_shows_toast_with_server_message_and_restores_column', async () => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { container } = render(
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <Board actor={{ type: 'human' }} />
        </MemoryRouter>
      </QueryClientProvider>,
    );

    const tile = await screen.findByText('Move me');
    const cardEl = tile.closest('[data-card-id="4"]') as HTMLElement;
    const backlogCol = container.querySelector('[data-column="backlog"]') as HTMLElement;
    const todoCol = container.querySelector('[data-column="todo"]') as HTMLElement;

    expect(backlogCol.contains(cardEl)).toBe(true);

    const store = new Map<string, string>();
    const dataTransfer = {
      setData: (type: string, val: string) => store.set(type, val),
      getData: (type: string) => store.get(type) ?? '',
      effectAllowed: 'move',
      dropEffect: 'move',
    };

    fireEvent.dragStart(cardEl, { dataTransfer });
    fireEvent.dragOver(todoCol, { dataTransfer });
    fireEvent.drop(todoCol, { dataTransfer });

    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('card 4 is frozen by lead: thaw it first');

    await waitFor(() => {
      const restored = container.querySelector('[data-column="backlog"] [data-card-id="4"]');
      const inTodo = container.querySelector('[data-column="todo"] [data-card-id="4"]');
      expect(restored).not.toBeNull();
      expect(inTodo).toBeNull();
    });
  });
});

describe('The board\'s address', () => {
  const detail = { ...cardInBacklog, id: 7, title: 'Seven', running: null, comment_count: 0, sub_cards: [] };

  beforeEach(() => {
    setStoredToken('user-token');
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        const json = (body: unknown, status = 200) =>
          new Response(JSON.stringify(body), { status });
        if (url.pathname === '/api/projects') return json([project]);
        if (url.pathname === '/api/cards/7') return json(detail);
        if (url.pathname === '/api/cards/7/why') {
          return json({ why: { code: 'waiting' }, sentence: 'waiting' });
        }
        if (url.pathname === '/api/cards/99') {
          return json({ error: { status: 404, code: 'not_found', message: 'no card 99' } }, 404);
        }
        if (url.pathname === '/api/cards') return json([cardInBacklog]);
        if (url.pathname === '/api/dispatcher') return json(dispatcherStatus);
        return json([]);
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  function board(address: string) {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    return render(
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={[address]}>
          <Board actor={{ type: 'human' }} />
          <Where />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  }

  function Where() {
    const location = useLocation();
    return <span data-testid="where">{`${location.pathname}${location.search}`}</span>;
  }

  it('t08_a_card_in_the_address_opens_its_panel_and_closing_it_leaves_the_board', async () => {
    board('/board?card=7');
    await screen.findByRole('heading', { name: 'Seven' });
    fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(screen.queryByRole('heading', { name: 'Seven' })).toBeNull());
    expect(screen.getByTestId('where').textContent).toBe('/board');
  });

  it('t08_clicking_a_tile_puts_the_card_in_the_address', async () => {
    board('/board');
    fireEvent.click(await screen.findByText('Move me'));
    await waitFor(() => expect(screen.getByTestId('where').textContent).toBe('/board?card=4'));
  });

  it('t08_an_id_that_is_no_card_shows_the_board_and_a_sentence', async () => {
    board('/board?card=99');
    const sentence = await screen.findByRole('status');
    expect(sentence.textContent).toBe('Card 99 does not exist.');
    expect(await screen.findByText('Move me')).toBeTruthy();
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});
