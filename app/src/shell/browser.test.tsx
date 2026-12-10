import { beforeEach, describe, expect, it } from 'vitest';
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
