import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import type { Actor } from './api/types';
import { setLocale } from './i18n';
import en from './i18n/en.json';
import fr from './i18n/fr.json';

/** The board as `actor` sees it; returns the requests the page made. */
function board(actor: Actor): string[] {
  const requests: string[] = [];
  window.sessionStorage.setItem('wzdr.token', 'token');
  vi.stubGlobal('fetch', async (input: string, init?: RequestInit) => {
    requests.push(`${init?.method ?? 'GET'} ${new URL(input).pathname}`);
    const body = input.includes('/api/whoami')
      ? actor
      : input.includes('/api/settings')
        ? { delegation: true, ui_language: null }
        : [];
    if (input.includes('/api/dispatcher')) return new Response('{}', { status: 503 });
    return new Response(JSON.stringify(body), { status: 200 });
  });
  render(<App />);
  return requests;
}

async function pickFrench(requests: string[]) {
  fireEvent.click(await screen.findByRole('button', { name: en['menu.button'] }));
  const button = await screen.findByRole('button', { name: en['language.fr'] });
  await waitFor(() => expect(requests).toContain('GET /api/settings'));
  fireEvent.click(button);
  await screen.findByRole('link', { name: fr['nav.board'] });
}

beforeEach(() => {
  setLocale('en');
  window.localStorage.clear();
});

afterEach(() => {
  cleanup();
  window.sessionStorage.clear();
  vi.unstubAllGlobals();
});

describe('the language switch', () => {
  it('translates the page and keeps the user’s choice on the server', async () => {
    const requests = board({ type: 'human' });
    await pickFrench(requests);
    await waitFor(() => expect(requests).toContain('PUT /api/settings/ui.language'));
  });

  it('changes no setting for anyone else', async () => {
    const requests = board({ type: 'lead' });
    await pickFrench(requests);
    expect(window.localStorage.getItem('wzdr.locale')).toBe('fr');
    expect(requests.filter((request) => request.startsWith('PUT'))).toEqual([]);
  });
});
