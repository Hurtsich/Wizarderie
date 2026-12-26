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

  it('leaves_the_state_of_the_history_entry_as_it_takes_the_token_out', async () => {
    window.history.replaceState({ idx: 0 }, '', '/#token=secret-123');
    await browserShell.serverInfo();
    expect(window.location.hash).toBe('');
    expect(window.history.state).toEqual({ idx: 0 });
  });
});

describe('browserShell sign-in and sign-out', () => {
  beforeEach(() => {
    clearStoredToken();
    window.localStorage.clear();
    window.history.replaceState(null, '', '/');
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  /** Answers a sign-in with `proof-1`, then `proof-2`…, and keeps what was sent. */
  function stubSession() {
    const calls: Array<{ method: string; url: string; proof?: string; body?: unknown }> = [];
    let given = 0;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const method = init?.method ?? 'GET';
        calls.push({
          method,
          url: String(input).replace(window.location.origin, ''),
          proof: (init?.headers as Record<string, string> | undefined)?.['Wzdr-Proof'],
          body: init?.body ? JSON.parse(String(init.body)) : undefined,
        });
        if (method !== 'POST') return new Response(null, { status: 204 });
        given += 1;
        return new Response(JSON.stringify({ proof: `proof-${given}` }), { status: 200 });
      }),
    );
    return calls;
  }

  it('t05_signs_in_with_a_code_or_a_token_keeps_the_proof_for_every_tab_and_no_token', async () => {
    const calls = stubSession();
    await browserShell.signIn('ABCDE-12345', 'code');
    // Of the whole origin, not of the tab: a new tab reads it.
    expect(window.localStorage.getItem('wzdr.proof')).toBe('proof-1');
    expect((await browserShell.serverInfo()).proof).toBe('proof-1');

    // Signing in again sends the half of the session it replaces, for the server to close it.
    await browserShell.signIn('a-token', 'token');
    expect((await browserShell.serverInfo()).proof).toBe('proof-2');
    const url = '/api/session';
    expect(calls).toEqual([
      { method: 'POST', url, proof: undefined, body: { code: 'ABCDE-12345' } },
      { method: 'POST', url, proof: 'proof-1', body: { token: 'a-token' } },
    ]);
    // The token is nowhere a script could find it later.
    expect(JSON.stringify({ ...window.localStorage })).not.toContain('a-token');
    expect(window.sessionStorage.getItem('wzdr.token')).toBeNull();
  });

  it('t05a_refuses_a_denied_sign_in_and_says_so', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('{"error":{"status":401}}', { status: 401 })),
    );
    await expect(browserShell.signIn('ABCDE-12345', 'code')).rejects.toThrow();
    expect(window.localStorage.getItem('wzdr.proof')).toBeNull();
  });

  it('t05b_leaving_ends_the_session_on_the_server_and_forgets_both_the_proof_and_a_token', async () => {
    const calls = stubSession();
    await browserShell.signIn('ABCDE-12345', 'code');
    window.sessionStorage.setItem('wzdr.token', 'a-rig-token');
    await browserShell.signOut();
    expect(calls.slice(1)).toEqual([
      { method: 'DELETE', url: '/api/session', proof: 'proof-1', body: undefined },
    ]);
    expect(window.localStorage.getItem('wzdr.proof')).toBeNull();
    expect(window.sessionStorage.getItem('wzdr.token')).toBeNull();

    // A page that holds no session has none to close.
    await browserShell.signOut();
    expect(calls.length).toBe(2);
  });

  it('t05c_tells_this_tab_when_another_one_signs_in_or_leaves', () => {
    const heard: boolean[] = [];
    const stop = browserShell.onSession?.((signedIn) => heard.push(signedIn));
    // What another tab writes: this tab's storage holds it when the event comes.
    const another = (key: string | null, proof: string | null) => {
      if (proof === null) window.localStorage.removeItem('wzdr.proof');
      else window.localStorage.setItem('wzdr.proof', proof);
      window.dispatchEvent(new StorageEvent('storage', { key }));
    };
    another('wzdr.proof', 'proof-1');
    another('wzdr.theme', 'proof-1');
    another('wzdr.proof', null);
    another(null, null);
    expect(heard).toEqual([true, false, false]);

    // A tab that holds a token of its own goes on with it.
    window.sessionStorage.setItem('wzdr.token', 'a-rig-token');
    another('wzdr.proof', null);
    window.sessionStorage.clear();
    stop?.();
    another('wzdr.proof', 'proof-2');
    expect(heard.length).toBe(3);
  });
});
