import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import { setLocale, t } from '../i18n';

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

  it('asks again and opens the board once the server is there', async () => {
    invoke.mockRejectedValueOnce('server_stopped: stopped').mockResolvedValue(INFO);
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: string) => {
        const path = new URL(input).pathname;
        if (path === '/api/stream') return new Response(new ReadableStream({ start() {} }));
        const body = path === '/api/whoami' ? { type: 'agent', role: 'qc', instance: 1 } : [];
        return new Response(JSON.stringify(body), { status: 200 });
      }),
    );
    render(<App />);
    await screen.findByRole('alert');
    screen.getByRole('button', { name: t('connection.retry') }).click();
    expect(await screen.findByRole('navigation')).toBeTruthy();
  });
});
