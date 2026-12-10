import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setStoredToken } from '../shell/browser';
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
});
