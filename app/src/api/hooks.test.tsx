import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setStoredToken } from '../shell/browser';
import { invalidateForEvent, queryKeys, useBoardStream } from './hooks';
import type { BoardEvent } from './types';

function event(kind: string, cardId: number | null = null): BoardEvent {
  return { id: 7, at: 1000, actor: 'user', kind, card_id: cardId, data: {} };
}

/** Every key in `keys` is cached, so that an invalidation shows on its state. */
function seeded(...keys: ReadonlyArray<readonly unknown[]>): QueryClient {
  const qc = new QueryClient();
  for (const key of keys) qc.setQueryData(key, []);
  return qc;
}

const invalidated = (qc: QueryClient, key: readonly unknown[]) =>
  qc.getQueryState(key)?.isInvalidated === true;

describe('useBoardStream', () => {
  const calls: string[] = [];

  /** The journal's reply to `tail=1`, and a stream that never ends. */
  function serve(journal: unknown[]) {
    calls.length = 0;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        calls.push(`${url.pathname}${url.search}`);
        if (url.pathname === '/api/events') {
          return new Response(JSON.stringify(journal), { status: 200 });
        }
        return new Response(new ReadableStream({ start() {} }), { status: 200 });
      }),
    );
  }

  function mount() {
    const qc = new QueryClient();
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={qc}>{children}</QueryClientProvider>
    );
    return renderHook(() => useBoardStream(true), { wrapper });
  }

  beforeEach(() => {
    setStoredToken('stream-token');
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t02_asks_the_tail_once_and_follows_from_that_id', async () => {
    serve([{ id: 4321, at: 1, actor: 'user', kind: 'card.created', data: {} }]);
    mount();
    await waitFor(() => expect(calls.some((call) => call.startsWith('/api/stream'))).toBe(true));
    expect(calls.filter((call) => call.startsWith('/api/events'))).toEqual(['/api/events?tail=1']);
    expect(calls.find((call) => call.startsWith('/api/stream'))).toBe('/api/stream?after=4321');
  });

  it('t02_follows_from_zero_on_an_empty_journal', async () => {
    serve([]);
    mount();
    await waitFor(() => expect(calls.some((call) => call.startsWith('/api/stream'))).toBe(true));
    expect(calls.find((call) => call.startsWith('/api/stream'))).toBe('/api/stream?after=0');
    expect(calls.filter((call) => call.startsWith('/api/events'))).toHaveLength(1);
  });

  it('t02_does_not_page_through_the_journal', async () => {
    // A full page would have made the old loop ask again.
    serve(Array.from({ length: 1000 }, (_, i) => ({ id: i + 1, at: 1, actor: 'user', kind: 'x.y', data: {} })));
    mount();
    await waitFor(() => expect(calls.some((call) => call.startsWith('/api/stream'))).toBe(true));
    expect(calls.filter((call) => call.startsWith('/api/events'))).toHaveLength(1);
    expect(calls.some((call) => call.includes('limit='))).toBe(false);
  });
});

describe('invalidateForEvent', () => {
  it('t03_a_note_invalidates_the_notes_and_not_the_cards', () => {
    const qc = seeded(queryKeys.notes, queryKeys.cards(), queryKeys.home);
    invalidateForEvent(qc, event('note.added'));
    expect(invalidated(qc, queryKeys.notes)).toBe(true);
    expect(invalidated(qc, queryKeys.cards())).toBe(false);
    expect(invalidated(qc, queryKeys.home)).toBe(false);
  });

  it('t03_an_answered_request_invalidates_the_home_and_that_request', () => {
    const qc = seeded(queryKeys.home, queryKeys.request(5), queryKeys.notes);
    invalidateForEvent(qc, event('request.answered', 3));
    expect(invalidated(qc, queryKeys.home)).toBe(true);
    expect(invalidated(qc, queryKeys.request(5))).toBe(true);
    expect(invalidated(qc, queryKeys.notes)).toBe(false);
  });

  it('t03_a_read_mention_invalidates_the_home', () => {
    const qc = seeded(queryKeys.home, queryKeys.cards(), queryKeys.notes);
    invalidateForEvent(qc, event('mention.read'));
    expect(invalidated(qc, queryKeys.home)).toBe(true);
    expect(invalidated(qc, queryKeys.cards())).toBe(false);
    expect(invalidated(qc, queryKeys.notes)).toBe(false);
  });

  it('t03_a_setting_still_invalidates_the_reason_of_the_open_card_and_the_home', () => {
    const qc = seeded(queryKeys.home, queryKeys.cardWhy(9), queryKeys.settings);
    invalidateForEvent(qc, event('setting.changed'));
    expect(invalidated(qc, queryKeys.home)).toBe(true);
    expect(invalidated(qc, queryKeys.cardWhy(9))).toBe(true);
    expect(invalidated(qc, queryKeys.settings)).toBe(true);
  });

  it('t03_cards_runs_and_requests_invalidate_the_home_and_the_logbook_too', () => {
    for (const kind of ['card.moved', 'run.ended', 'request.asked']) {
      const qc = seeded(queryKeys.home, queryKeys.cards(), queryKeys.logbook(24), queryKeys.logbook(12));
      invalidateForEvent(qc, event(kind, 1));
      expect(invalidated(qc, queryKeys.home), kind).toBe(true);
      expect(invalidated(qc, queryKeys.cards()), kind).toBe(true);
      expect(invalidated(qc, queryKeys.logbook(24)), kind).toBe(true);
      expect(invalidated(qc, queryKeys.logbook(12)), kind).toBe(true);
    }
  });

  it('t03_a_note_or_a_mention_leaves_the_logbook_alone', () => {
    for (const kind of ['note.added', 'mention.read']) {
      const qc = seeded(queryKeys.logbook(24));
      invalidateForEvent(qc, event(kind));
      expect(invalidated(qc, queryKeys.logbook(24)), kind).toBe(false);
    }
  });
});
