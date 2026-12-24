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
  used_by: [], merge_mode: 'local',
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

describe('Board lanes', () => {
  const alpha: Project = {
    ...project,
    id: 1,
    slug: 'alpha',
    name: 'Alpha',
    description: 'First project line',
    status: 'active',
  };
  const beta: Project = {
    ...project,
    id: 2,
    slug: 'beta',
    name: 'Beta',
    description: 'Second project line',
    status: 'scoping',
  };
  const alphaCard: Card = {
    ...cardInBacklog,
    id: 11,
    project_id: 1,
    title: 'Alpha task',
    status: 'backlog',
  };
  const betaCard: Card = {
    ...cardInBacklog,
    id: 22,
    project_id: 2,
    title: 'Beta task',
    status: 'todo',
  };
  const betaDoneCard: Card = {
    ...cardInBacklog,
    id: 23,
    project_id: 2,
    title: 'Beta done',
    status: 'done',
  };

  let movedCalls: Array<{ id: number; body: unknown }> = [];
  let createdCalls: Array<unknown> = [];

  function mockBoard(projectsList: Project[], cardsList: Card[]) {
    movedCalls = [];
    createdCalls = [];
    setStoredToken('user-token');
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = new URL(String(input));
        const method = init?.method ?? 'GET';
        const json = (body: unknown, status = 200) =>
          new Response(JSON.stringify(body), { status });

        if (url.pathname === '/api/stream') {
          return new Response(new ReadableStream({ start() {} }), { status: 200 });
        }
        if (url.pathname === '/api/projects') return json(projectsList);
        if (url.pathname === '/api/cards' && method === 'GET') return json(cardsList);
        if (url.pathname === '/api/cards' && method === 'POST') {
          const body = JSON.parse(String(init?.body ?? '{}'));
          createdCalls.push(body);
          return json({ ...cardInBacklog, id: 99, project_id: 2, title: body.title }, 201);
        }
        const moveMatch = url.pathname.match(/^\/api\/cards\/(\d+)\/move$/);
        if (moveMatch && method === 'POST') {
          const id = Number(moveMatch[1]);
          const body = JSON.parse(String(init?.body ?? '{}'));
          movedCalls.push({ id, body });
          return json({ ok: true });
        }
        if (url.pathname === '/api/cards/22') {
          return json({ ...betaCard, running: null, comment_count: 0, sub_cards: [] });
        }
        if (url.pathname === '/api/cards/22/why') {
          return json({ why: { code: 'waiting' }, sentence: 'waiting' });
        }
        if (url.pathname === '/api/dispatcher') return json(dispatcherStatus);
        return json([]);
      }),
    );
  }

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    window.localStorage.clear();
  });

  function renderBoard(address = '/board') {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    return render(
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={[address]}>
          <Board actor={{ type: 'human' }} />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  }

  it('t02_one_project_renders_no_lane_header_and_no_picker', async () => {
    mockBoard([alpha], [alphaCard]);
    const { container } = renderBoard();
    await screen.findByText('Alpha task');
    expect(container.querySelector('[data-lane-header]')).toBeNull();
    expect(screen.queryByLabelText('Project')).toBeNull();
    expect(container.querySelectorAll('[data-column]')).toHaveLength(5);
  });

  it('t03_two_projects_render_two_lanes_and_board_header_counts', async () => {
    mockBoard([beta, alpha], [alphaCard, betaCard, betaDoneCard]);
    const { container } = renderBoard();
    await screen.findByText('Alpha task');
    await screen.findByText('Beta task');

    const lanes = container.querySelectorAll('[data-component="lane"]');
    expect(lanes).toHaveLength(2);
    expect(lanes[0].getAttribute('data-lane')).toBe('alpha');
    expect(lanes[1].getAttribute('data-lane')).toBe('beta');

    expect(container.querySelectorAll('[data-lane="alpha"] [data-column]')).toHaveLength(5);
    expect(container.querySelectorAll('[data-lane="beta"] [data-column]')).toHaveLength(5);

    expect(container.querySelector('[data-board-column-count="backlog"]')?.textContent).toBe('1');
    expect(container.querySelector('[data-board-column-count="todo"]')?.textContent).toBe('1');
    expect(container.querySelector('[data-board-column-count="in_progress"]')?.textContent).toBe('0');
    expect(container.querySelector('[data-board-column-count="review"]')?.textContent).toBe('0');
    expect(container.querySelector('[data-board-column-count="done"]')?.textContent).toBe('1');

    const alphaHeader = container.querySelector('[data-lane-header="alpha"]') as HTMLElement;
    expect(alphaHeader.querySelector('[data-lane-status="active"]')?.textContent).toContain('Active');
    expect(alphaHeader.querySelector('[data-lane-description]')?.textContent).toBe('First project line');
    expect(alphaHeader.querySelector('[data-lane-count]')?.textContent).toBe('1 open');

    const betaHeader = container.querySelector('[data-lane-header="beta"]') as HTMLElement;
    expect(betaHeader.querySelector('[data-lane-status="scoping"]')?.textContent).toContain('Scoping');
    expect(betaHeader.querySelector('[data-lane-count]')?.textContent).toBe('1 open');
  });

  it('t04_folded_lane_persists_across_mounts_and_query_params_open_it', async () => {
    mockBoard([alpha, beta], [alphaCard, betaCard]);
    const first = renderBoard('/board');
    await screen.findByText('Beta task');

    fireEvent.click(screen.getByRole('button', { name: 'Fold Beta' }));
    await waitFor(() => expect(screen.queryByText('Beta task')).toBeNull());
    expect(first.container.querySelectorAll('[data-lane="beta"] [data-column]')).toHaveLength(0);
    first.unmount();

    const second = renderBoard('/board');
    await screen.findByText('Alpha task');
    expect(second.container.querySelectorAll('[data-lane="beta"] [data-column]')).toHaveLength(0);
    second.unmount();

    const byLane = renderBoard('/board?lane=beta');
    await screen.findByText('Beta task');
    expect(byLane.container.querySelectorAll('[data-lane="beta"] [data-column]')).toHaveLength(5);
    byLane.unmount();

    const refold = renderBoard('/board');
    fireEvent.click(await screen.findByRole('button', { name: 'Fold Beta' }));
    await waitFor(() => expect(screen.queryByText('Beta task')).toBeNull());
    refold.unmount();

    renderBoard('/board?card=22');
    await screen.findByText('Beta task');
    await screen.findByRole('heading', { name: 'Beta task' });
  });

  it('t05_drop_moves_within_same_lane_and_ignores_other_lane', async () => {
    mockBoard([alpha, beta], [alphaCard, betaCard]);
    const { container } = renderBoard('/board');
    await screen.findByText('Alpha task');

    const cardEl = container.querySelector('[data-card-id="11"]') as HTMLElement;
    const alphaTodo = container.querySelector('[data-lane="alpha"] [data-column="todo"]') as HTMLElement;
    const betaTodo = container.querySelector('[data-lane="beta"] [data-column="todo"]') as HTMLElement;

    const store = new Map<string, string>();
    const dataTransfer = {
      setData: (type: string, val: string) => store.set(type, val),
      getData: (type: string) => store.get(type) ?? '',
      effectAllowed: 'move',
      dropEffect: 'move',
    };

    fireEvent.dragStart(cardEl, { dataTransfer });
    fireEvent.dragOver(betaTodo, { dataTransfer });
    fireEvent.drop(betaTodo, { dataTransfer });
    expect(movedCalls).toHaveLength(0);

    fireEvent.dragStart(cardEl, { dataTransfer });
    fireEvent.dragOver(alphaTodo, { dataTransfer });
    fireEvent.drop(alphaTodo, { dataTransfer });
    await waitFor(() => expect(movedCalls).toHaveLength(1));
    expect(movedCalls[0]).toEqual({ id: 11, body: { to: 'todo', position: undefined } });
  });

  it('t06_new_card_from_lane_plus_creates_in_that_lane_project', async () => {
    mockBoard([alpha, beta], [alphaCard, betaCard]);
    renderBoard('/board');
    await screen.findByText('Beta task');

    fireEvent.click(screen.getByRole('button', { name: 'New card in Beta' }));
    const dialog = await screen.findByRole('dialog');
    expect(dialog.textContent).toContain('Beta');

    fireEvent.change(screen.getByLabelText('Title'), {
      target: { value: 'Created in Beta' },
    });
    fireEvent.click(screen.getByRole('button', { name: 'Create and launch' }));

    await waitFor(() => expect(createdCalls).toHaveLength(1));
    expect(createdCalls[0]).toMatchObject({
      project: 'beta',
      title: 'Created in Beta',
    });
  });

  it('t07_single_and_zero_lanes_hide_unlaned_done_project_cards', async () => {
    const doneZeta: Project = { ...beta, id: 3, slug: 'zeta', name: 'Zeta', status: 'done' };
    const zetaDoneCard: Card = { ...betaCard, id: 33, project_id: 3, title: 'Zeta done', status: 'done' };
    const alphaDone = { ...alpha, status: 'done' as const };
    const alphaDoneCard: Card = { ...alphaCard, title: 'Alpha done', status: 'done' };

    mockBoard([alpha, doneZeta], [alphaCard, zetaDoneCard]);
    const single = renderBoard('/board');
    await screen.findByText('Alpha task');
    expect(screen.queryByText('Zeta done')).toBeNull();
    single.unmount();

    mockBoard([alphaDone, doneZeta], [alphaDoneCard, zetaDoneCard]);
    renderBoard('/board');
    await screen.findByText('No active project lane.');
    expect(screen.queryByText('Alpha done')).toBeNull();
    expect(screen.queryByText('Zeta done')).toBeNull();
  });
});
