import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, useLocation } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { BoardEvent } from '../../api/types';
import { setStoredToken } from '../../shell/browser';

let push: ((e: BoardEvent) => void) | null = null;
let stopped = 0;
vi.mock('../../api/stream', () => ({
  follow: (_after: number, onEvent: (e: BoardEvent) => void) => {
    push = onEvent;
    return () => {
      stopped += 1;
      push = null;
    };
  },
}));

import { Timeline } from './Timeline';

const ev = (id: number, over: Partial<BoardEvent> = {}): BoardEvent =>
  ({ id, at: 1_700_000_000_000 + id, actor: 'user', kind: 'card.created', card_id: id, project_id: 1, data: { title: `T${id}` }, ...over }) as BoardEvent;

const page = (from: number, n: number) => Array.from({ length: n }, (_, i) => ev(from - i));

function Where() {
  const loc = useLocation();
  return <output data-testid="where">{loc.pathname + loc.search}</output>;
}

describe('Timeline', () => {
  let asked: string[];
  let replies: (url: URL) => unknown;
  beforeEach(() => {
    setStoredToken('user-token');
    asked = [];
    stopped = 0;
    push = null;
    replies = (url) => {
      if (url.pathname === '/api/projects') return [{ id: 1, slug: 'demo', name: 'Demo' }];
      if (url.pathname === '/api/events/families') return ['card.', 'run.'];
      if (url.searchParams.has('tail')) return url.searchParams.get('tail') === '1' ? [ev(500)] : page(500, 100).reverse();
      return page(Number(url.searchParams.get('before') ?? 500) - 1, 3);
    };
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        asked.push(`${url.pathname}${url.search}`);
        return new Response(JSON.stringify(replies(url)), { status: 200 });
      }),
    );
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  const show = (address = '/settings/timeline') =>
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <MemoryRouter initialEntries={[address]}>
          <Timeline />
          <Where />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  const ids = () => [...document.querySelectorAll('[data-event-id]')].map((e) => Number(e.getAttribute('data-event-id')));

  it('t05_a_filter_is_read_from_the_address_and_written_to_it', async () => {
    show('/settings/timeline?kind=run.&card=7');
    await waitFor(() => expect(asked.some((u) => u.startsWith('/api/events?kind=run.&card=7'))).toBe(true));
    expect((screen.getByLabelText('Card number') as HTMLInputElement).value).toBe('7');
    expect((screen.getByLabelText('Family') as HTMLSelectElement).value).toBe('run.');

    fireEvent.change(screen.getByLabelText('Actor'), { target: { value: 'worker-1' } });
    await waitFor(() => expect(screen.getByTestId('where').textContent).toContain('actor=worker-1'));
    expect(screen.getByTestId('where').textContent).toContain('kind=run.');
    await waitFor(() => expect(asked.some((u) => u.includes('actor=worker-1'))).toBe(true));

    fireEvent.change(screen.getByLabelText('Family'), { target: { value: '' } });
    await waitFor(() => expect(screen.getByTestId('where').textContent).not.toContain('kind='));
  });

  it('t05_older_adds_a_page_under_the_first_with_nothing_twice', async () => {
    show();
    await waitFor(() => expect(ids()).toHaveLength(100));
    expect(ids()[0]).toBe(500); // newest first
    replies = (url) => {
      if (url.searchParams.has('before')) return [ev(401), ev(400), ev(399)];
      return page(500, 100).reverse();
    };
    fireEvent.click(screen.getByRole('button', { name: 'Older' }));
    await waitFor(() => expect(ids()).toHaveLength(102));
    expect(new Set(ids()).size).toBe(ids().length);
    expect(ids()[ids().length - 1]).toBe(399);
    expect(asked.some((u) => u.includes('before=401'))).toBe(true);
  });

  it('t05_an_event_of_the_stream_that_passes_the_filter_comes_on_top_and_one_that_does_not_does_not', async () => {
    replies = (url) => {
      if (url.pathname === '/api/projects') return [{ id: 1, slug: 'demo', name: 'Demo' }];
      if (url.pathname === '/api/events/families') return ['run.'];
      if (url.searchParams.has('tail')) return [ev(10, { kind: 'run.ended', card_id: 3 })];
      return [ev(10, { kind: 'run.ended', card_id: 3 })];
    };
    show('/settings/timeline?kind=run.&card=3');
    await waitFor(() => expect(ids()).toEqual([10]));
    await waitFor(() => expect(push).not.toBeNull());

    act(() => push?.(ev(11, { kind: 'run.started', card_id: 3 })));
    expect(ids()).toEqual([11, 10]);
    // Another card, another family, another actor: none of them.
    act(() => push?.(ev(12, { kind: 'run.started', card_id: 4 })));
    act(() => push?.(ev(13, { kind: 'card.moved', card_id: 3 })));
    // An event the page already read from the journal is not added again.
    act(() => push?.(ev(10, { kind: 'run.ended', card_id: 3 })));
    // The same event twice is one.
    act(() => push?.(ev(11, { kind: 'run.started', card_id: 3 })));
    expect(ids()).toEqual([11, 10]);
  });

  it('t05_the_actor_and_the_project_of_a_streamed_event_are_judged_too', async () => {
    replies = (url) => {
      if (url.pathname === '/api/projects') return [{ id: 1, slug: 'demo', name: 'Demo' }];
      if (url.pathname === '/api/events/families') return ['card.'];
      return [ev(10, { actor: 'worker-1' })];
    };
    show('/settings/timeline?actor=worker-1&project=demo');
    await waitFor(() => expect(ids()).toEqual([10]));
    await waitFor(() => expect(push).not.toBeNull());
    act(() => push?.(ev(11, { actor: 'worker-2' })));
    act(() => push?.(ev(12, { actor: 'worker-1', project_id: 2 })));
    expect(ids()).toEqual([10]);
    act(() => push?.(ev(13, { actor: 'worker-1', project_id: 1 })));
    expect(ids()).toEqual([13, 10]);
  });

  it('t05_the_stream_is_followed_again_when_the_filter_changes_and_stopped_on_leaving', async () => {
    const view = show();
    await waitFor(() => expect(push).not.toBeNull());
    fireEvent.change(screen.getByLabelText('Actor'), { target: { value: 'x' } });
    await waitFor(() => expect(stopped).toBeGreaterThanOrEqual(1));
    view.unmount();
    expect(stopped).toBeGreaterThanOrEqual(2);
  });

  /** A journal whose first answer of `held` waits; an event written meanwhile is in the answers given after it. */
  function journal(held: 'cursor' | 'page') {
    const events = [ev(10)];
    const reads = { page: 0, cursor: 0 };
    let release = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        if (url.pathname === '/api/projects' || url.pathname === '/api/events/families') {
          return new Response('[]', { status: 200 });
        }
        const what = url.searchParams.get('tail') === '1' ? 'cursor' : 'page';
        reads[what] += 1;
        // A page says what the journal held when it was asked; the cursor, when it answers.
        const asked = events.slice();
        if (what === held && reads[what] === 1) await gate;
        const body = what === 'cursor' ? events.slice(-1) : url.searchParams.has('tail') ? asked : asked.reverse();
        return new Response(JSON.stringify(body), { status: 200 });
      }),
    );
    return { reads, release: () => release(), write: (id: number) => events.push(ev(id)) };
  }

  it.each(['', '?kind=card.'])(
    't05_an_event_written_between_the_page_and_the_cursor_is_shown %s',
    async (search) => {
      const server = journal('cursor');
      show(`/settings/timeline${search}`);
      await waitFor(() => expect(ids()).toEqual([10]));
      server.write(11);
      server.release();
      // The stream follows from 11, so it never says it.
      await waitFor(() => expect(ids()).toEqual([11, 10]));
      expect(server.reads.page).toBe(2);
    },
  );

  it('t05_a_first_page_still_in_flight_when_the_cursor_is_read_is_read_again', async () => {
    const server = journal('page');
    show();
    await waitFor(() => expect(server.reads.page).toBe(1));
    server.write(11);
    await waitFor(() => expect(push).not.toBeNull());
    server.release();
    await waitFor(() => expect(ids()).toEqual([11, 10]));
    expect(server.reads.page).toBe(2);
  });

  it('t05_an_older_page_asked_before_the_cursor_is_read_is_kept', async () => {
    let releaseCursor = () => {};
    let releaseOlder = () => {};
    const cursor = new Promise<void>((resolve) => (releaseCursor = resolve));
    const older = new Promise<void>((resolve) => (releaseOlder = resolve));
    let newest = 500;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        let body: BoardEvent[] = [];
        if (url.searchParams.get('tail') === '1') {
          await cursor;
          body = [ev(newest)];
        } else if (url.searchParams.has('tail')) {
          body = page(newest, 100).reverse();
        } else if (url.searchParams.has('before')) {
          await older;
          body = [ev(Number(url.searchParams.get('before')) - 1)];
        }
        return new Response(JSON.stringify(body), { status: 200 });
      }),
    );
    show();
    await waitFor(() => expect(ids()).toHaveLength(100));
    fireEvent.click(screen.getByRole('button', { name: 'Older' }));
    newest = 501;
    releaseCursor();
    await waitFor(() => expect(push).not.toBeNull());
    releaseOlder();
    // The event written meanwhile, and still an older page under the first one, read again from its new end.
    await waitFor(() => expect(ids()[0]).toBe(501));
    await waitFor(() => expect(ids()).toHaveLength(101));
    expect(ids()[100]).toBe(401);
  });

  it('t05_each_event_has_its_card_as_a_link_and_a_sentence', async () => {
    show();
    await waitFor(() => expect(ids()).toHaveLength(100));
    const first = document.querySelector('[data-event-id="500"]')!;
    expect(first.textContent).toContain('Card created: T500');
    expect(first.querySelector('a')?.getAttribute('href')).toBe('/board?card=500');
  });

  it('t05_a_filter_with_no_event_says_so', async () => {
    replies = (url) => (url.pathname === '/api/projects' ? [] : []);
    show('/settings/timeline?card=9');
    expect(await screen.findByText('No event matches.')).toBeTruthy();
  });

  it('t05_the_family_select_lists_only_families_in_the_journal_and_the_current_filter', async () => {
    const options = () =>
      [...(screen.getByLabelText('Family') as HTMLSelectElement).options].map((o) => o.value);
    const journalEvents = [
      ev(1, { kind: 'card.created', actor: 'alice', project_id: 1, card_id: 1 }),
      ev(2, { kind: 'run.started', actor: 'bob', project_id: 1, card_id: 2 }),
      ev(3, { kind: 'setting.changed', actor: 'user', project_id: 1, card_id: null }),
    ];

    replies = (url) => {
      if (url.pathname === '/api/projects') return [{ id: 1, slug: 'demo', name: 'Demo' }];
      if (url.pathname === '/api/events/families') return ['card.', 'run.', 'setting.'];
      if (url.searchParams.has('tail')) {
        return url.searchParams.get('tail') === '1' ? [journalEvents[2]] : journalEvents;
      }
      const kind = url.searchParams.get('kind');
      const actor = url.searchParams.get('actor');
      return journalEvents
        .filter((e) => (!kind || e.kind.startsWith(kind)) && (!actor || e.actor === actor))
        .reverse();
    };
    show();
    await waitFor(() => expect(ids()).toEqual([3, 2, 1]));
    await waitFor(() => expect(options()).toEqual(['', 'card.', 'run.', 'setting.']));

    // Selecting a family keeps every journal family in the select so another can be chosen directly.
    fireEvent.change(screen.getByLabelText('Family'), { target: { value: 'run.' } });
    await waitFor(() => expect(ids()).toEqual([2]));
    expect(options()).toEqual(['', 'card.', 'run.', 'setting.']);
    fireEvent.change(screen.getByLabelText('Family'), { target: { value: 'card.' } });
    await waitFor(() => expect(ids()).toEqual([1]));
    expect(options()).toEqual(['', 'card.', 'run.', 'setting.']);

    // An actor filter with no matching event still keeps every journal family in the select.
    fireEvent.change(screen.getByLabelText('Actor'), { target: { value: 'nobody' } });
    await waitFor(() => expect(screen.getByText('No event matches.')).toBeTruthy());
    expect(options()).toEqual(['', 'card.', 'run.', 'setting.']);
    cleanup();

    // A live event of a new family adds it to the select.
    replies = (url) => {
      if (url.pathname === '/api/projects') return [];
      if (url.pathname === '/api/events/families') return ['card.', 'run.'];
      return [ev(1, { kind: 'card.created' }), ev(2, { kind: 'run.started' })];
    };
    show();
    await waitFor(() => expect(ids()).toEqual([2, 1]));
    await waitFor(() => expect(options()).toEqual(['', 'card.', 'run.']));
    await waitFor(() => expect(push).not.toBeNull());
    act(() => push?.(ev(3, { kind: 'harness.disabled' })));
    await waitFor(() => expect(options()).toEqual(['', 'card.', 'harness.', 'run.']));
    cleanup();

    // Empty journal with no filter: only the "All kinds" option.
    replies = () => [];
    show();
    await waitFor(() => expect(screen.getByText('No event matches.')).toBeTruthy());
    expect(options()).toEqual(['']);
    cleanup();

    // Empty journal with a family filter: "All kinds" plus that filter's family.
    show('/settings/timeline?kind=setting.');
    await waitFor(() => expect(screen.getByText('No event matches.')).toBeTruthy());
    expect(options()).toEqual(['', 'setting.']);
  });
});
