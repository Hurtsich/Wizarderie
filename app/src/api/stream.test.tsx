import { QueryClient } from '@tanstack/react-query';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setStoredToken } from '../shell/browser';
import { invalidateForEvent, queryKeys } from './hooks';
import { follow } from './stream';
import type { BoardEvent } from './types';

describe('SSE stream client', () => {
  beforeEach(() => {
    setStoredToken('stream-token');
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('t04_follow_parses_chunked_sse_and_reconnects_with_last_id', async () => {
    const encoder = new TextEncoder();
    const calls: Array<{ url: string; headers: Record<string, string> }> = [];
    let attempt = 0;

    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      attempt += 1;
      calls.push({
        url: String(input),
        headers: (init?.headers ?? {}) as Record<string, string>,
      });

      if (attempt === 1) {
        const stream = new ReadableStream<Uint8Array>({
          start(controller) {
            controller.enqueue(encoder.encode('id: 41\ndata: {"id":41,"at":1000,'));
            controller.enqueue(
              encoder.encode('"actor":"user","kind":"card.created","data":{}}\n\n: keep-alive\n\n'),
            );
            controller.close();
          },
        });
        return new Response(stream, {
          status: 200,
          headers: { 'Content-Type': 'text/event-stream' },
        });
      }

      const stream2 = new ReadableStream<Uint8Array>({
        start(controller) {
          controller.enqueue(
            encoder.encode(
              'id: 42\ndata: {"id":42,"at":2000,"actor":"lead","kind":"card.moved","data":{}}\n\n',
            ),
          );
        },
      });
      return new Response(stream2, {
        status: 200,
        headers: { 'Content-Type': 'text/event-stream' },
      });
    });

    vi.stubGlobal('fetch', fetchMock);

    const events: BoardEvent[] = [];
    const stop = follow(0, (e) => events.push(e), { reconnectDelayMs: 10 });

    await vi.waitFor(() => {
      expect(events.length).toBe(2);
    });

    stop();

    expect(events[0].id).toBe(41);
    expect(events[0].kind).toBe('card.created');
    expect(events[1].id).toBe(42);
    expect(events[1].kind).toBe('card.moved');

    expect(calls[0].url).toContain('/api/stream?after=0');
    expect(calls[0].headers.Authorization).toBe('Bearer stream-token');
    expect(calls[1].url).toContain('/api/stream?after=41');
    expect(calls[1].headers['Last-Event-ID']).toBe('41');
  });

  it('t04a_a_refusal_under_a_session_replaced_meanwhile_is_asked_again_under_the_new_one', async () => {
    setStoredToken('');
    window.localStorage.setItem('wzdr.proof', 'old');
    const proofs: Array<string | undefined> = [];
    vi.stubGlobal('fetch', async (_input: string, init?: RequestInit) => {
      const proof = (init?.headers as Record<string, string>)['Wzdr-Proof'];
      proofs.push(proof);
      if (proof === 'new') return new Response(new ReadableStream({ start() {} }));
      // Another tab signs in again while the old half is being refused.
      window.localStorage.setItem('wzdr.proof', 'new');
      return new Response(null, { status: 401 });
    });
    const refused = vi.fn();
    const stop = follow(0, () => {}, { reconnectDelayMs: 5, onUnauthorized: refused });
    await vi.waitFor(() => expect(proofs).toEqual(['old', 'new']));
    expect(refused).not.toHaveBeenCalled();
    stop();
    window.localStorage.clear();
  });

  it('t04b_invalidate_for_event_refreshes_open_parent_card_and_why', async () => {
    const qc = new QueryClient();
    const invalidateSpy = vi.spyOn(qc, 'invalidateQueries');
    qc.setQueryData(queryKeys.card(1), { id: 1, sub_cards: [] });
    qc.setQueryData(queryKeys.cardWhy(1), { why: { code: 'waiting' }, sentence: 'waiting' });

    invalidateForEvent(qc, {
      id: 99,
      at: 3000,
      actor: 'user',
      kind: 'card.moved',
      card_id: 2,
      data: {},
    });

    const card1State = qc.getQueryState(queryKeys.card(1));
    const why1State = qc.getQueryState(queryKeys.cardWhy(1));
    expect(card1State?.isInvalidated).toBe(true);
    expect(why1State?.isInvalidated).toBe(true);
    expect(invalidateSpy).toHaveBeenCalled();
  });

  it('t04c_invalidate_for_event_refreshes_card_comments_on_review_and_return', async () => {
    const qc = new QueryClient();
    qc.setQueryData(queryKeys.cardComments(1), []);
    qc.setQueryData(queryKeys.cardRequests(1), []);

    invalidateForEvent(qc, {
      id: 100,
      at: 3100,
      actor: 'reviewer',
      kind: 'card.reviewed',
      card_id: 1,
      data: {},
    });

    expect(qc.getQueryState(queryKeys.cardComments(1))?.isInvalidated).toBe(true);
    expect(qc.getQueryState(queryKeys.cardRequests(1))?.isInvalidated).toBe(true);

    qc.setQueryData(queryKeys.cardComments(2), []);
    invalidateForEvent(qc, {
      id: 101,
      at: 3200,
      actor: 'dispatcher',
      kind: 'card.returned',
      card_id: 2,
      data: {},
    });

    expect(qc.getQueryState(queryKeys.cardComments(2))?.isInvalidated).toBe(true);
  });
});

describe('the shared stream', () => {
  beforeEach(() => {
    setStoredToken('stream-token');
    document.documentElement.removeAttribute('data-stream');
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    document.documentElement.removeAttribute('data-stream');
  });

  it('t05_marks_the_page_live_while_it_follows_the_journal', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(new ReadableStream({ start() {} }), { status: 200 })),
    );
    expect(document.documentElement.getAttribute('data-stream')).toBeNull();
    const stop = follow(0, () => {});
    await vi.waitFor(() =>
      expect(document.documentElement.getAttribute('data-stream')).toBe('live'),
    );
    stop();
    expect(document.documentElement.getAttribute('data-stream')).toBeNull();
  });

  it('t05b_a_refused_credential_tells_the_page_and_stops', async () => {
    const fetchMock = vi.fn(async () => new Response('{"error":{"status":401}}', { status: 401 }));
    vi.stubGlobal('fetch', fetchMock);
    const refused = vi.fn();
    const stop = follow(0, () => {}, { onUnauthorized: refused, reconnectDelayMs: 1 });
    await vi.waitFor(() => expect(refused).toHaveBeenCalledTimes(1));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(refused).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(document.documentElement.getAttribute('data-stream')).toBeNull();
    stop();
  });
});
