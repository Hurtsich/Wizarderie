import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Activity, Doing } from '../../api/types';
import { setLocale } from '../../i18n';
import { LiveLine } from './LiveLine';

function show(active: Activity[], who = 'human') {
  const asked: string[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      asked.push(String(input));
      return new Response(JSON.stringify(String(input).endsWith('/whoami') ? { type: who } : active));
    }),
  );
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const { container } = render(
    <QueryClientProvider client={client}>
      <LiveLine run={12} kind="work" />
      <LiveLine run={12} kind="work" />
      <LiveLine run={13} kind="merge" />
    </QueryClientProvider>,
  );
  const line = () => container.querySelector('[data-live-line="12"]');
  return { asked, client, container, line };
}

const at = (doing: Doing, since = Date.now()): Activity[] => [
  { run: 12, card: 7, doing, since },
  { run: 13, card: 8, doing: { kind: 'starts' }, since },
];

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  setLocale('en');
});

describe('LiveLine', () => {
  it.each<[Doing, string, string]>([
    [
      { kind: 'does', action: 'runs', command: 'make check', about: null, purpose: 'tests' },
      'running the tests',
      'lance les tests',
    ],
    [{ kind: 'does', action: 'edits', path: 'src/shop/cart.py' }, 'editing cart.py', 'modifie cart.py'],
    [
      { kind: 'does', action: 'runs', command: 'ls -la\necho', about: null, purpose: null },
      'running ls -la',
      'lance ls -la',
    ],
    [{ kind: 'thinks' }, 'thinking', 'réfléchit'],
  ])('t03_says_%j', async (doing, en, fr) => {
    const english = show(at(doing));
    await waitFor(() => expect(english.line()?.textContent).toBe(en));
    // One reading for the three lines, and a merge's own words.
    expect(english.asked.filter((url) => url.endsWith('/api/activity')).length).toBe(1);
    expect(english.container.querySelector('[data-live-line="13"]')?.textContent).toBe('preparing the merge');
    cleanup();
    setLocale('fr');
    const french = show(at(doing));
    await waitFor(() => expect(french.line()?.textContent).toBe(fr));
  });

  it('t03_an_action_that_lasts_says_since_when', async () => {
    const { line } = show(at({ kind: 'thinks' }, Date.now() - 180_000));
    await waitFor(() => expect(line()?.textContent).toMatch(/^thinking since .*\d\d/));
  });

  it('t03_says_nothing_of_a_run_the_server_does_not_name_and_an_agent_does_not_ask', async () => {
    const none = show([]);
    await waitFor(() => expect(none.asked.some((url) => url.endsWith('/api/activity'))).toBe(true));
    expect(none.container.textContent).toBe('');
    cleanup();
    const agent = show(at({ kind: 'thinks' }), 'agent');
    await waitFor(() => expect(agent.client.getQueryState(['whoami'])?.status).toBe('success'));
    // The page is drawn again with who reads it known.
    await act(async () => {});
    expect(agent.asked.filter((url) => url.endsWith('/api/activity'))).toEqual([]);
  });
});
