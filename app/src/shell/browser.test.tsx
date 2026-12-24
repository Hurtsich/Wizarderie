import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { browserShell, clearStoredToken } from './browser';

describe('browserShell', () => {
  beforeEach(() => {
    clearStoredToken();
    window.history.replaceState(null, '', '/');
  });

  it('reads token from URL hash into sessionStorage and strips it from URL', async () => {
    window.history.replaceState(null, '', '/?project=demo#token=secret-123');
    const info = await browserShell.serverInfo();
    expect(info.token).toBe('secret-123');
    expect(window.location.hash).toBe('');
    expect(window.location.search).toBe('?project=demo');
    expect(window.sessionStorage.getItem('wzdr.token')).toBe('secret-123');
  });
});

describe('browserShell sign-in and sign-out', () => {
  beforeEach(() => {
    clearStoredToken();
    window.history.replaceState(null, '', '/');
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('t05_signs_in_with_a_code_or_a_token_for_a_cookie_and_keeps_no_token', async () => {
    const calls: Array<{ url: string; method: string; body: unknown }> = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        calls.push({
          url: String(input),
          method: init?.method ?? 'GET',
          body: init?.body ? JSON.parse(String(init.body)) : undefined,
        });
        return new Response(null, { status: 204 });
      }),
    );

    await browserShell.signIn('ABCDE-12345', 'code');
    await browserShell.signIn('a-token', 'token');

    expect(calls).toEqual([
      { url: `${window.location.origin}/api/session`, method: 'POST', body: { code: 'ABCDE-12345' } },
      { url: `${window.location.origin}/api/session`, method: 'POST', body: { token: 'a-token' } },
    ]);
    // The session is the server's cookie, which no script reads: the tab keeps no token.
    expect(window.sessionStorage.getItem('wzdr.token')).toBeNull();
  });

  it('t05a_refuses_a_denied_sign_in_and_says_so', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('{"error":{"status":401}}', { status: 401 })),
    );
    await expect(browserShell.signIn('ABCDE-12345', 'code')).rejects.toThrow();
    expect(window.sessionStorage.getItem('wzdr.token')).toBeNull();
  });

  it('t05b_leaving_ends_the_session_on_the_server_and_forgets_the_token', async () => {
    const calls: Array<{ url: string; method: string }> = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        calls.push({ url: String(input), method: init?.method ?? 'GET' });
        return new Response(null, { status: 204 });
      }),
    );
    window.sessionStorage.setItem('wzdr.token', 'a-rig-token');
    await browserShell.signOut();
    expect(calls).toEqual([{ url: `${window.location.origin}/api/session`, method: 'DELETE' }]);
    expect(window.sessionStorage.getItem('wzdr.token')).toBeNull();
  });
});
