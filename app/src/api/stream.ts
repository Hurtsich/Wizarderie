import { getShell } from '../shell';
import { credential } from './credential';
import type { BoardEvent } from './types';

export interface FollowOptions {
  reconnectDelayMs?: number;
  /** The server refused this page's credential (401/403): the page is not signed in any more. */
  onUnauthorized?: () => void;
}

const DEFAULT_RECONNECT_DELAY_MS = 500;
/**
 * A browser opens at most six connections to one origin, HTTP/1.1's own limit, and every tab of
 * the board that held a stream of its own took one of them: at six, the next page load waited for
 * a slot (30 s). So **one tab** holds the one stream, through a lock the browser releases when the
 * tab goes (a reload or a closed tab), and hands every event to the others over a channel.
 */
const LOCK_NAME = 'wzdr.journal.stream';
const CHANNEL_NAME = 'wzdr.journal.stream';

interface Subscriber {
  /** Events at or below this id happened before the subscriber came: they are not for it. */
  after: number;
  onEvent: (event: BoardEvent) => void;
  onUnauthorized?: () => void;
}

type Message =
  | { type: 'event'; event: BoardEvent }
  | { type: 'ready' }
  | { type: 'hello' }
  | { type: 'refused' };

interface Shared {
  subscribers: Set<Subscriber>;
  /** The highest event id this page has seen: where its next connection starts. */
  lastId: number;
  /** Whether this page follows the journal now (the marker `data-stream="live"` on `<html>`). */
  live: boolean;
  reconnectDelayMs: number;
  /** Stops the fetch loop of this page, while it holds one. */
  wire: (() => void) | null;
  /** `null` in a browser that cannot share a stream between its tabs: each tab keeps its own. */
  channel: BroadcastChannel | null;
  leader: boolean;
  /** Aborts the request of the lock while it still waits. */
  abortLock: AbortController | null;
  /** Ends the lock this tab holds. */
  releaseLock: (() => void) | null;
  listening: boolean;
}

const state: Shared = {
  subscribers: new Set(),
  lastId: 0,
  live: false,
  reconnectDelayMs: DEFAULT_RECONNECT_DELAY_MS,
  wire: null,
  channel: null,
  leader: false,
  abortLock: null,
  releaseLock: null,
  listening: false,
};

const canShare = (): boolean =>
  typeof navigator !== 'undefined' &&
  typeof navigator.locks?.request === 'function' &&
  typeof BroadcastChannel === 'function';

function setLive(live: boolean): void {
  if (state.live === live) return;
  state.live = live;
  if (typeof document !== 'undefined') {
    if (live) document.documentElement.setAttribute('data-stream', 'live');
    else document.documentElement.removeAttribute('data-stream');
  }
  // The tab that holds the stream tells the others it is up, and answers one that comes later.
  if (live && state.leader) post({ type: 'ready' });
}

function post(message: Message): void {
  try {
    state.channel?.postMessage(message);
  } catch {
    // A channel closed between two tabs says nothing.
  }
}

function receive(event: BoardEvent): void {
  if (typeof event.id === 'number' && event.id > state.lastId) state.lastId = event.id;
  for (const subscriber of state.subscribers) {
    if (typeof event.id !== 'number' || event.id > subscriber.after) {
      subscriber.onEvent(event);
    }
  }
}

function stopWire(): void {
  state.wire?.();
  state.wire = null;
}

/** The page's credential is refused: it is not signed in any more, and no tab of it is. */
function refuse(own: boolean): void {
  stopWire();
  setLive(false);
  if (own) post({ type: 'refused' });
  for (const subscriber of state.subscribers) subscriber.onUnauthorized?.();
}

/**
 * One fetch-based SSE connection to `/api/stream` from `state.lastId`, reconnecting with
 * `Last-Event-ID` when it ends or errors. The stop function aborts it.
 */
function openWire(
  onEvent: (event: BoardEvent) => void,
  onRefused: () => void,
  onOpen: () => void,
): () => void {
  let stopped = false;
  let reconnected = false;
  let controller: AbortController | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const scheduleReconnect = () => {
    if (stopped) return;
    reconnected = true;
    timer = setTimeout(() => {
      timer = null;
      void connect();
    }, state.reconnectDelayMs);
  };

  const connect = async () => {
    if (stopped) return;
    controller = new AbortController();
    const signal = controller.signal;

    try {
      const info = await getShell().serverInfo();
      if (stopped) return;

      const base = info.url.replace(/\/$/, '');
      const headers: Record<string, string> = {
        Accept: 'text/event-stream',
        ...credential(info),
      };
      if (reconnected || state.lastId > 0) {
        headers['Last-Event-ID'] = String(state.lastId);
      }

      const response = await fetch(
        `${base}/api/stream?after=${encodeURIComponent(state.lastId)}`,
        { method: 'GET', headers, signal },
      );

      if (!response.ok || !response.body) {
        if (response.status === 401 || response.status === 403) {
          // Another tab may have signed in again while this was asked: that session is this page's too.
          if ((await getShell().serverInfo()).proof !== info.proof) {
            scheduleReconnect();
            return;
          }
          stopped = true;
          onRefused();
          return;
        }
        scheduleReconnect();
        return;
      }

      onOpen();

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
            if (Number.isFinite(numericId) && numericId > state.lastId) {
              state.lastId = numericId;
            }
          } else if (typeof parsed.id === 'number' && parsed.id > state.lastId) {
            state.lastId = parsed.id;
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

/** The tab that holds the lock streams the journal and hands every event to its channel. */
function becomeLeader(): void {
  state.leader = true;
  if (state.wire !== null) return;
  state.wire = openWire(
    (event) => {
      receive(event);
      post({ type: 'event', event });
    },
    () => refuse(true),
    () => setLive(true),
  );
}

function onMessage(data: Message): void {
  switch (data.type) {
    case 'event':
      receive(data.event);
      break;
    case 'ready':
      if (!state.leader) setLive(true);
      break;
    case 'hello':
      if (state.leader && state.live) post({ type: 'ready' });
      break;
    case 'refused':
      refuse(false);
      break;
  }
}

/** Stops what this tab holds: its connection, and the lock it leads with or still waits for. */
function stepDown(): void {
  stopWire();
  const abort = state.abortLock;
  state.abortLock = null;
  abort?.abort();
  const release = state.releaseLock;
  state.releaseLock = null;
  state.leader = false;
  release?.();
}

/** The page is going (or goes into the back/forward cache): it lets the lock go at once. */
function onPageHide(): void {
  setLive(false);
  stepDown();
}

/** The page comes back from the back/forward cache: it asks for the stream again. */
function onPageShow(event: PageTransitionEvent): void {
  if (event.persisted && state.subscribers.size > 0) start();
}

function start(): void {
  if (canShare()) {
    if (state.channel === null) {
      state.channel = new BroadcastChannel(CHANNEL_NAME);
      state.channel.onmessage = (event: MessageEvent) => onMessage(event.data as Message);
    }
    if (!state.listening && typeof window !== 'undefined') {
      window.addEventListener('pagehide', onPageHide);
      window.addEventListener('pageshow', onPageShow);
      state.listening = true;
    }
    // A tab that already leads answers; otherwise the one that holds the lock will, when it opens.
    post({ type: 'hello' });
    if (state.leader || state.abortLock !== null) return;
    const abort = new AbortController();
    state.abortLock = abort;
    void navigator.locks
      .request(LOCK_NAME, { mode: 'exclusive', signal: abort.signal }, () => {
        if (state.abortLock === abort) state.abortLock = null;
        if (state.subscribers.size === 0) return Promise.resolve();
        return new Promise<void>((resolve) => {
          state.releaseLock = resolve;
          becomeLeader();
        });
      })
      .catch(() => {
        // The wait was aborted with the last subscriber: this tab held nothing.
        if (state.abortLock === abort) state.abortLock = null;
      });
    return;
  }
  // No lock to share with: this page holds a connection of its own for its subscribers.
  if (state.wire === null) {
    state.wire = openWire(
      receive,
      () => refuse(true),
      () => setLive(true),
    );
  }
}

function shutdown(): void {
  setLive(false);
  stepDown();
  if (state.listening && typeof window !== 'undefined') {
    window.removeEventListener('pagehide', onPageHide);
    window.removeEventListener('pageshow', onPageShow);
    state.listening = false;
  }
  state.channel?.close();
  state.channel = null;
  state.lastId = 0;
  state.reconnectDelayMs = DEFAULT_RECONNECT_DELAY_MS;
}

/**
 * Follows the journal's live stream from `after`: this page holds the one connection of its
 * browser when no other tab does, and receives the events another tab streams otherwise.
 */
export function follow(
  after: number,
  onEvent: (event: BoardEvent) => void,
  options?: FollowOptions,
): () => void {
  if (state.subscribers.size === 0) {
    state.reconnectDelayMs = options?.reconnectDelayMs ?? DEFAULT_RECONNECT_DELAY_MS;
  }
  const subscriber: Subscriber = { after, onEvent, onUnauthorized: options?.onUnauthorized };
  if (Number.isFinite(after) && after > state.lastId) state.lastId = after;
  state.subscribers.add(subscriber);
  start();
  let stopped = false;
  return () => {
    if (stopped) return;
    stopped = true;
    state.subscribers.delete(subscriber);
    if (state.subscribers.size === 0) shutdown();
  };
}
