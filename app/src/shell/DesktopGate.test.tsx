import { cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import { setLocale, t } from '../i18n';
import { RETRY_MS } from './DesktopGate';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({
  isTauri: () => true,
  invoke,
  Channel: class {},
}));

const INFO = { url: 'http://127.0.0.1:1', token: 'user-token' };

beforeEach(() => {
  setLocale('en');
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  invoke.mockReset();
  vi.unstubAllGlobals();
});

/** The application's window, once it says what stops it. */
async function alert(): Promise<string> {
  render(<App />);
  const said = (await screen.findByRole('alert')).textContent ?? '';
  // Never the browser's form: the window has no code of `wzdr open` to type.
  expect(screen.queryByLabelText(t('auth.tokenLabel'))).toBeNull();
  expect(screen.queryByRole('textbox')).toBeNull();
  return said;
}

describe('the application that cannot reach the board', () => {
  it.each([
    ['server_stopped: the server was stopped', 'connection.stopped'],
    ['binary_missing: cannot run wzdr', 'connection.binaryMissing'],
    ['start_failed: it did not answer', 'connection.startFailed'],
    ['cannot read user token at x', 'connection.unknown'],
  ] as const)('says the cause the shell gives: %s', async (error, key) => {
    invoke.mockRejectedValue(error);
    expect(await alert()).toBe(t(key));
    expect(screen.getByText(error)).toBeTruthy();
  });

  it('says the window is refused when the server runs and its request gets no answer', async () => {
    invoke.mockResolvedValue(INFO);
    // What a refused preflight gives a page: no status, no body.
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')));
    expect(await alert()).toBe(t('connection.refused'));
  });

  it('says the server refuses it when the answer is a refusal', async () => {
    invoke.mockResolvedValue(INFO);
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('{}', { status: 401 })),
    );
    expect(await alert()).toBe(t('connection.denied'));
  });

  /** A board that answers as `actor`, until `broken` says it does not. */
  function board(broken: { now: boolean } = { now: false }) {
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: string) => {
        const path = new URL(input).pathname;
        if (broken.now) throw new TypeError('Failed to fetch');
        if (path === '/api/stream') return new Response(new ReadableStream({ start() {} }));
        const body = path === '/api/whoami' ? { type: 'agent', role: 'qc', instance: 1 } : [];
        return new Response(JSON.stringify(body), { status: 200 });
      }),
    );
  }

  it('asks again by itself and opens the board once the server is there', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    invoke.mockRejectedValueOnce('server_stopped: stopped').mockResolvedValue(INFO);
    board();
    render(<App />);
    await screen.findByRole('alert');
    // Nobody presses anything: the screen says the window follows.
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(await screen.findByRole('navigation')).toBeTruthy();
  });

  it('asks at once on the button', async () => {
    invoke.mockRejectedValueOnce('server_stopped: stopped').mockResolvedValue(INFO);
    board();
    render(<App />);
    await screen.findByRole('alert');
    screen.getByRole('button', { name: t('connection.retry') }).click();
    expect(await screen.findByRole('navigation')).toBeTruthy();
  });

  it('keeps the pages while the server is away, says why above them, and follows', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const broken = { now: false };
    invoke.mockResolvedValue(INFO);
    board(broken);
    render(<App />);
    const pages = await screen.findByRole('navigation');

    broken.now = true;
    invoke.mockRejectedValue('server_stopped: stopped');
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect((await screen.findByRole('alert')).textContent).toBe(t('connection.stopped'));
    // The very same page: what was typed or running in it is still there.
    expect(screen.getByRole('navigation')).toBe(pages);

    broken.now = false;
    invoke.mockResolvedValue(INFO);
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(screen.getByRole('navigation')).toBe(pages);
  });

  it('offers no sign out: the shell would sign it straight back in', async () => {
    invoke.mockResolvedValue(INFO);
    board();
    render(<App />);
    (await screen.findByRole('button', { name: t('menu.button') })).click();
    // The menu is open: who is signed in is said in it.
    await screen.findByRole('group', { name: t('language.label') });
    expect(screen.queryByRole('button', { name: t('auth.signOut') })).toBeNull();
  });
});
