import { getShell } from '../shell';
import type { BoardEvent } from './types';

export interface FollowOptions {
  reconnectDelayMs?: number;
}

const DEFAULT_RECONNECT_DELAY_MS = 500;

/**
 * Opens a fetch-based SSE connection to `/api/stream` so the Bearer token travels in a header.
 * Reconnects with `Last-Event-ID` and `?after=` when the stream closes or errors.
 */
export function follow(
  after: number,
  onEvent: (e: BoardEvent) => void,
  options?: FollowOptions,
): () => void {
  const reconnectDelayMs = options?.reconnectDelayMs ?? DEFAULT_RECONNECT_DELAY_MS;
  let stopped = false;
  let lastId = after;
  let hasReconnected = false;
  let controller: AbortController | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const scheduleReconnect = () => {
    if (stopped) return;
    hasReconnected = true;
    timer = setTimeout(() => {
      timer = null;
      void connect();
    }, reconnectDelayMs);
  };

  const connect = async () => {
    if (stopped) return;
    controller = new AbortController();
    const signal = controller.signal;

    try {
      const { url, token } = await getShell().serverInfo();
      if (stopped) return;

      const base = url.replace(/\/$/, '');
      const headers: Record<string, string> = {
        Accept: 'text/event-stream',
      };
      if (token) {
        headers.Authorization = `Bearer ${token}`;
      }
      if (hasReconnected || lastId > after) {
        headers['Last-Event-ID'] = String(lastId);
      }

      const response = await fetch(`${base}/api/stream?after=${encodeURIComponent(lastId)}`, {
        method: 'GET',
        headers,
        signal,
      });

      if (!response.ok || !response.body) {
        if (response.status === 401 || response.status === 403) {
          return;
        }
        scheduleReconnect();
        return;
      }

      const reader = response.body.getReader();
      const decoder = new TextDecoder('utf-8');
      let buffer = '';
      let eventId: string | null = null;
      let dataLines: string[] = [];

      const dispatchEvent = () => {
        if (dataLines.length === 0) {
          eventId = null;
          return;
        }
        const raw = dataLines.join('\n');
        const idToken = eventId;
        eventId = null;
        dataLines = [];

        try {
          const parsed = JSON.parse(raw) as BoardEvent;
          if (idToken !== null && idToken.length > 0) {
            const numericId = Number(idToken);
            if (Number.isFinite(numericId)) {
              lastId = numericId;
            }
          } else if (typeof parsed.id === 'number') {
            lastId = parsed.id;
          }
          if (!stopped) {
            onEvent(parsed);
          }
        } catch {
          // Ignore malformed JSON payloads in stream.
        }
      };

      const processLine = (rawLine: string) => {
        const line = rawLine.endsWith('\r') ? rawLine.slice(0, -1) : rawLine;
        if (line === '') {
          dispatchEvent();
          return;
        }
        if (line.startsWith(':')) {
          return;
        }
        const colon = line.indexOf(':');
        const field = colon === -1 ? line : line.slice(0, colon);
        const value = colon === -1 ? '' : line.slice(colon + 1).replace(/^ /, '');
        if (field === 'data') {
          dataLines.push(value);
        } else if (field === 'id') {
          eventId = value;
        }
      };

      while (!stopped) {
        const { done, value } = await reader.read();
        if (done) {
          buffer += decoder.decode();
          break;
        }
        buffer += decoder.decode(value, { stream: true });
        let newlineIdx = buffer.indexOf('\n');
        while (newlineIdx !== -1) {
          const line = buffer.slice(0, newlineIdx);
          buffer = buffer.slice(newlineIdx + 1);
          processLine(line);
          newlineIdx = buffer.indexOf('\n');
        }
      }

      if (buffer.length > 0) {
        processLine(buffer);
      }

      if (!stopped) {
        scheduleReconnect();
      }
    } catch {
      if (!stopped) {
        scheduleReconnect();
      }
    }
  };

  void connect();

  return () => {
    stopped = true;
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    if (controller) {
      controller.abort();
      controller = null;
    }
  };
}
