import { afterEach, describe, expect, it, vi } from 'vitest';
import { setLocale } from '../i18n';
import { api } from './client';

vi.mock('../shell', () => ({
  getShell: () => ({ serverInfo: async () => ({ url: 'http://x', token: 't' }) }),
}));

describe('api', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('asks the server to write its refusals in the page language', async () => {
    const sent: Record<string, string>[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (_url: string, init: { headers: Record<string, string> }) => {
        sent.push(init.headers);
        return new Response('{}', { status: 200 });
      }),
    );
    setLocale('fr');
    await api('GET', '/api/ping');
    setLocale('en');
    await api('GET', '/api/ping');
    expect(sent.map((h) => h['Accept-Language'])).toEqual(['fr', 'en']);
  });
});
