import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { ESLint } from 'eslint';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import type { Actor } from './api/types';
import { setLocale, t } from './i18n';
import en from './i18n/en.json';
import fr from './i18n/fr.json';

beforeEach(() => {
  setLocale('en');
});

afterEach(() => {
  cleanup();
  window.sessionStorage.clear();
  window.localStorage.clear();
  window.history.pushState(null, '', '/');
  vi.unstubAllGlobals();
});

/** The app as `actor` sees it, at `path`, with `count` things waiting; returns the requests it made. */
function open(actor: Actor, path = '/', count = 3): string[] {
  const requests: string[] = [];
  window.sessionStorage.setItem('wzdr.token', 'token');
  window.history.pushState(null, '', path);
  vi.stubGlobal('fetch', async (input: string, init?: RequestInit) => {
    const url = new URL(input);
    requests.push(`${init?.method ?? 'GET'} ${url.pathname}`);
    if (url.pathname === '/api/stream') return new Response(new ReadableStream({ start() {} }));
    if (url.pathname === '/api/dispatcher') return new Response('{}', { status: 503 });
    const body =
      url.pathname === '/api/whoami'
        ? actor
        : url.pathname === '/api/settings'
          ? { delegation: true, ui_language: null, ui_theme: null }
          : url.pathname === '/api/home'
            ? { count, answers: [], sessions: [], last_event: 0, awaiting: {} }
            : url.pathname === '/api/ops/incidents'
              ? { open: [], recent: [] }
              : [];
    return new Response(JSON.stringify(body), { status: 200 });
  });
  render(<App />);
  return requests;
}

describe('the shell', () => {
  it('t01_renders_the_five_links_and_the_users_count', async () => {
    const requests = open({ type: 'human' });
    await screen.findByRole('link', { name: new RegExp(`^${en['nav.home']}`) });
    for (const key of ['nav.board', 'nav.mine', 'nav.deliverables', 'nav.lead'] as const) {
      expect(screen.getByRole('link', { name: en[key] })).toBeTruthy();
    }
    const home = await screen.findByRole('link', { name: /3 things wait for you/ });
    await waitFor(() => expect(requests).toContain('GET /api/events'));
    expect(requests.filter((request) => request === 'GET /api/events').length).toBe(1);
    expect(home.getAttribute('href')).toBe('/');
    expect(screen.getByRole('link', { name: en['nav.board'] }).getAttribute('href')).toBe('/board');
  });

  it('t01_shows_no_count_when_nothing_waits', async () => {
    const requests = open({ type: 'human' }, '/', 0);
    await waitFor(() => expect(requests).toContain('GET /api/home'));
    expect(screen.getByRole('link', { name: en['nav.home'] })).toBeTruthy();
  });

  it('t01_an_agents_token_sees_the_board_first_and_no_count', async () => {
    const requests = open({
      type: 'agent',
      role: 'worker',
      instance: 1,
      run: 3,
      card: 10,
      kind: 'work',
      harness: 'fake',
    });
    await screen.findByRole('link', { name: en['nav.board'] });
    const links = screen.getAllByRole('link').map((link) => link.textContent);
    expect(links[0]).toBe(en['nav.board']);
    expect(links).toContain(en['nav.home']);
    await waitFor(() => expect(requests).toContain('GET /api/settings'));
    expect(requests).not.toContain('GET /api/home');
    expect(screen.queryByText(/wait for you/)).toBeNull();
  });

  it('t05_docs_tab_is_shown_for_every_actor_and_reads_nothing_of_the_board', async () => {
    const actors: Actor[] = [
      { type: 'human' },
      { type: 'lead' },
      {
        type: 'agent',
        role: 'worker',
        instance: 1,
        run: 3,
        card: 10,
        kind: 'work',
        harness: 'fake',
      },
    ];
    for (const actor of actors) {
      const requests = open(actor, '/docs');
      const docsLink = await screen.findByRole('link', { name: en['nav.docs'] });
      expect(docsLink.getAttribute('href')).toBe('/docs');
      await screen.findByRole('heading', { level: 1, name: 'wzdr guide' });
      expect(requests.filter((r) => r.startsWith('GET /api/docs'))).toEqual([]);
      cleanup();
      window.sessionStorage.clear();
      vi.unstubAllGlobals();
    }
  });
});

describe('the settings', () => {
  it('t01_settings_tab_is_shown_for_user_and_lead_not_for_agent', async () => {
    for (const actor of [{ type: 'human' }, { type: 'lead' }] as const) {
      open(actor);
      const settingsLink = await screen.findByRole('link', { name: en['nav.settings'] });
      expect(settingsLink.getAttribute('href')).toBe('/settings');
      const navLinks = screen.getAllByRole('link').map((link) => link.textContent);
      expect(navLinks.indexOf(en['nav.settings'])).toBeGreaterThan(navLinks.indexOf(en['nav.lead']));
      expect(navLinks.indexOf(en['nav.settings'])).toBeLessThan(navLinks.indexOf(en['nav.docs']));
      cleanup();
      window.sessionStorage.clear();
      vi.unstubAllGlobals();
    }

    const requests = open(
      {
        type: 'agent',
        role: 'worker',
        instance: 1,
        run: 3,
        card: 10,
        kind: 'work',
        harness: 'fake',
      },
      '/settings',
    );
    await screen.findByRole('link', { name: en['nav.board'] });
    expect(screen.queryByRole('link', { name: en['nav.settings'] })).toBeNull();
    expect(document.querySelector('main[data-page="home"]')).not.toBeNull();
    expect(requests).not.toContain('GET /api/ops/incidents');
  });

  it('t01_settings_dot_tracks_open_incidents', async () => {
    const withIncident = (count: number) => {
      window.sessionStorage.setItem('wzdr.token', 'token');
      vi.stubGlobal('fetch', async (input: string) => {
        const url = new URL(input);
        if (url.pathname === '/api/stream') return new Response(new ReadableStream({ start() {} }));
        if (url.pathname === '/api/dispatcher') return new Response('{}', { status: 503 });
        if (url.pathname === '/api/whoami') return new Response(JSON.stringify({ type: 'human' }), { status: 200 });
        if (url.pathname === '/api/settings') {
          return new Response(JSON.stringify({ delegation: true, ui_language: null, ui_theme: null }), { status: 200 });
        }
        if (url.pathname === '/api/home') {
          return new Response(JSON.stringify({ count: 0, answers: [], sessions: [], last_event: 0, awaiting: {} }), { status: 200 });
        }
        if (url.pathname === '/api/ops/incidents') {
          return new Response(
            JSON.stringify({
              open: count > 0 ? [{ kind: 'run_failed' }] : [],
              recent: [],
            }),
            { status: 200 },
          );
        }
        return new Response('[]', { status: 200 });
      });
      render(<App />);
    };

    withIncident(1);
    await screen.findByTestId('settings-incident-dot');
    expect(screen.getByText(en['nav.incidentsOpenOne'])).toBeTruthy();
    cleanup();
    window.sessionStorage.clear();
    vi.unstubAllGlobals();

    withIncident(0);
    await screen.findByRole('link', { name: en['nav.settings'] });
    expect(screen.queryByTestId('settings-incident-dot')).toBeNull();
  });

  it('t01_each_of_the_nine_addresses_draws_its_tab_as_chosen', async () => {
    const addresses: Array<[string, string]> = [
      ['/settings', 'general'],
      ['/settings/harnesses', 'harnesses'],
      ['/settings/roles', 'roles'],
      ['/settings/configuration', 'configuration'],
      ['/settings/incidents', 'incidents'],
      ['/settings/diagnostic', 'diagnostic'],
      ['/settings/consumption', 'consumption'],
      ['/settings/performance', 'performance'],
      ['/settings/timeline', 'timeline'],
    ];

    for (const [path, tabId] of addresses) {
      open({ type: 'human' }, path);
      await waitFor(() => {
        expect(document.querySelector('main[data-page="settings"]')).not.toBeNull();
      });
      const chosen = screen
        .getAllByRole('tab')
        .find((el) => el.getAttribute('aria-selected') === 'true');
      expect(chosen?.id, path).toBe(`settings-tab-${tabId}`);
      expect(document.querySelector(`section[data-settings-tab="${tabId}"]`), path).not.toBeNull();
      cleanup();
      window.sessionStorage.clear();
      vi.unstubAllGlobals();
    }
  });
});

describe('the projects', () => {
  it('t01_the_navigation_shows_projects_between_the_board_and_mine', async () => {
    open({ type: 'human' });
    await screen.findByRole('link', { name: en['nav.projects'] });
    const links = screen.getAllByRole('link').map((link) => link.textContent);
    expect(links.indexOf(en['nav.projects'])).toBeGreaterThan(links.indexOf(en['nav.board']));
    expect(links.indexOf(en['nav.projects'])).toBeLessThan(links.indexOf(en['nav.mine']));
    expect(screen.getByRole('link', { name: en['nav.projects'] }).getAttribute('href')).toBe('/projects');
  });

  it('t01_the_two_addresses_render_their_pages_and_an_unknown_slug_says_so', async () => {
    open({ type: 'human' }, '/projects');
    const list = await waitFor(() => {
      const found = document.querySelector('main[data-page="projects"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(list.querySelector('h2')?.textContent).toBe(en['nav.projects']);
    cleanup();
    vi.unstubAllGlobals();

    open({ type: 'human' }, '/projects/no-such-project');
    const page = await waitFor(() => {
      const found = document.querySelector('main[data-page="project"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(page.querySelector('h2')?.textContent).toBe('no-such-project');
    await waitFor(() =>
      expect(page.querySelector('[role="status"]')?.textContent).toBe(t('projects.notFound')),
    );
  });
});

describe('the pages', () => {
  const pages: Array<[string, string, string]> = [
    ['/', 'home', 'nav.home'],
    ['/mine', 'mine', 'nav.mine'],
    ['/deliverables', 'deliverables', 'nav.deliverables'],
    ['/nowhere', 'not-found', 'notFound.title'],
  ];

  for (const language of ['en', 'fr'] as const) {
    it(`t05_each_stub_page_renders_its_title_in_${language}`, async () => {
      const catalogue: Record<string, string> = language === 'en' ? en : fr;
      for (const [path, page, key] of pages) {
        setLocale(language);
        open({ type: 'human' }, path);
        const main = await waitFor(() => {
          const found = document.querySelector(`main[data-page="${page}"]`);
          expect(found, path).not.toBeNull();
          return found as HTMLElement;
        });
        expect(main.querySelector('h2')?.textContent, path).toBe(catalogue[key]);
        cleanup();
        window.sessionStorage.clear();
        vi.unstubAllGlobals();
      }
    });
  }
});

describe('App and i18n rules', () => {
  it('t05_app_renders_the_catalogue_and_a_missing_key_returns_itself', () => {
    render(<App />);
    expect(screen.getByRole('heading').textContent).toBe(en['app.name']);
    expect(t('missing.key')).toBe('missing.key');
  });

  // ESLint over all `src/**/*.tsx` exceeds Vitest's 5 s default under parallel load (~1-2 s alone, ~6-10 s loaded).
  it('t05_no_component_holds_literal_user_facing_string', async () => {
    const eslint = new ESLint();

    const badText = await eslint.lintText(
      'export function Bad() { return <div>Literal text</div>; }',
      { filePath: 'src/components/Bad.tsx' },
    );
    expect(
      badText[0].messages.some((m) => m.ruleId === 'wzdr/no-literal-jsx-text'),
    ).toBe(true);

    const badAttr = await eslint.lintText(
      'export function BadAttr() { return <input placeholder="Literal" />; }',
      { filePath: 'src/components/BadAttr.tsx' },
    );
    expect(
      badAttr[0].messages.some((m) => m.ruleId === 'wzdr/no-literal-jsx-text'),
    ).toBe(true);

    const badExprs = await eslint.lintText(
      'export function B({x}:{x:boolean}) { return <div title={"Hello"}>{"Literal text"}{x ? "Yes" : `No way`}{x && "And"}</div>; }',
      { filePath: 'src/components/BadExprs.tsx' },
    );
    expect(
      badExprs[0].messages.filter((m) => m.ruleId === 'wzdr/no-literal-jsx-text').length,
    ).toBe(4);

    const results = await eslint.lintFiles(['src/**/*.tsx']);
    const violations = results.flatMap((r) =>
      r.messages
        .filter((m) => m.ruleId === 'wzdr/no-literal-jsx-text')
        .map((m) => `${r.filePath}:${m.line}:${m.message}`),
    );
    expect(violations).toEqual([]);
  }, 30_000);
});

describe('the sign-in screen', () => {
  afterEach(() => {
    cleanup();
    window.sessionStorage.clear();
    window.localStorage.clear();
    window.history.pushState(null, '', '/');
    vi.unstubAllGlobals();
  });

  function stubServer(state: { signed: boolean }, asked: string[]) {
    vi.stubGlobal('fetch', async (input: string, init?: RequestInit) => {
      const url = new URL(input);
      const method = init?.method ?? 'GET';
      if (url.pathname === '/api/session' && method === 'POST') {
        const body = JSON.parse(String(init?.body ?? '{}')) as { code?: string; token?: string };
        asked.push(`POST ${url.pathname} ${body.code ?? body.token ?? ''}`);
        if (body.code === 'ABCDE12345' || body.token === 'the-real-token') {
          state.signed = true;
          return new Response('{"proof":"a-proof"}', { status: 200 });
        }
        return new Response('{"error":{"status":401,"code":"unauthorized"}}', { status: 401 });
      }
      asked.push(`${method} ${url.pathname}`);
      if (!state.signed) {
        return new Response('{"error":{"status":401,"code":"unauthorized"}}', { status: 401 });
      }
      if (url.pathname === '/api/stream') return new Response(new ReadableStream({ start() {} }));
      if (url.pathname === '/api/dispatcher') return new Response('{}', { status: 503 });
      const body =
        url.pathname === '/api/whoami'
          ? { type: 'human' }
          : url.pathname === '/api/settings'
            ? { delegation: true, ui_language: null, ui_theme: null }
            : url.pathname === '/api/home'
              ? { count: 0, answers: [], sessions: [], last_event: 0, awaiting: {} }
              : url.pathname === '/api/ops/incidents'
                ? { open: [], recent: [] }
                : [];
      return new Response(JSON.stringify(body), { status: 200 });
    });
  }

  it('t05_a_page_with_no_session_asks_for_a_code_and_signs_in_with_one', async () => {
    const state = { signed: false };
    const asked: string[] = [];
    window.history.pushState(null, '', '/board');
    stubServer(state, asked);

    render(<App />);
    await screen.findByText(new RegExp(en['auth.title']));
    // Nothing was attempted yet: the page was simply not signed in.
    expect(screen.queryByRole('alert')).toBeNull();

    // A mistyped code is said as a code; a wrong token as a token.
    fireEvent.change(screen.getByLabelText(en['auth.tokenLabel']), {
      target: { value: 'WRONG-12345' },
    });
    fireEvent.click(screen.getByRole('button', { name: en['auth.submit'] }));
    await waitFor(() =>
      expect(screen.getByRole('alert').textContent).toBe(en['auth.codeRejected']),
    );
    fireEvent.change(screen.getByLabelText(en['auth.tokenLabel']), {
      target: { value: 'not-a-token' },
    });
    fireEvent.click(screen.getByRole('button', { name: en['auth.submit'] }));
    await waitFor(() =>
      expect(screen.getByRole('alert').textContent).toBe(en['auth.invalidToken']),
    );

    fireEvent.change(screen.getByLabelText(en['auth.tokenLabel']), {
      target: { value: 'ABCDE12345' },
    });
    fireEvent.click(screen.getByRole('button', { name: en['auth.submit'] }));
    await screen.findByRole('link', { name: new RegExp(`^${en['nav.board']}`) });
    expect(asked).toContain('POST /api/session ABCDE12345');
  });

  it('t05b_a_session_ended_while_the_page_is_open_asks_to_sign_in_again', async () => {
    const state = { signed: true };
    const asked: string[] = [];
    window.history.pushState(null, '', '/board');
    stubServer(state, asked);
    // The session is closed on the server while the page is open: its stream is refused.
    const stub = globalThis.fetch as unknown as (input: string, init?: RequestInit) => Promise<Response>;
    vi.stubGlobal('fetch', async (input: string, init?: RequestInit) => {
      if (new URL(input).pathname === '/api/stream') {
        return new Response('{"error":{"status":401,"code":"unauthorized"}}', { status: 401 });
      }
      return stub(input, init);
    });

    render(<App />);
    await waitFor(() =>
      expect(screen.getByRole('alert').textContent).toBe(en['auth.sessionEnded']),
    );
    expect(screen.getByLabelText(en['auth.tokenLabel'])).toBeTruthy();
  });

  /** Another tab wrote (or removed) the proof the tabs of a browser share. */
  function anotherTab(proof: string | null) {
    if (proof === null) window.localStorage.removeItem('wzdr.proof');
    else window.localStorage.setItem('wzdr.proof', proof);
    fireEvent(window, new StorageEvent('storage', { key: 'wzdr.proof' }));
  }

  it('t05c_the_page_leaves_and_comes_back_with_the_other_tabs', async () => {
    const state = { signed: true };
    window.history.pushState(null, '', '/board');
    window.localStorage.setItem('wzdr.proof', 'one');
    stubServer(state, []);
    render(<App />);
    const board = { name: new RegExp(`^${en['nav.board']}`) };
    await screen.findByRole('link', board);

    state.signed = false;
    anotherTab(null);
    await screen.findByLabelText(en['auth.tokenLabel']);
    expect(screen.queryByRole('link', board)).toBeNull();

    state.signed = true;
    anotherTab('two');
    await screen.findByRole('link', board);
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('t05d_a_session_replaced_in_another_tab_leaves_the_page_and_its_form_as_they_are', async () => {
    window.history.pushState(null, '', '/');
    window.localStorage.setItem('wzdr.proof', 'one');
    const asked: string[] = [];
    stubServer({ signed: true }, asked);
    render(<App />);
    const link = await screen.findByRole('link', { name: new RegExp(`^${en['nav.board']}`) });
    await waitFor(() => expect(asked).toContain('GET /api/stream'));
    const before = asked.filter((one) => one === 'GET /api/whoami').length;
    anotherTab('two');
    // It asks who it is again, under the new session…
    await waitFor(() =>
      expect(asked.filter((one) => one === 'GET /api/whoami').length).toBeGreaterThan(before),
    );
    // …and nothing was unmounted: the very same element is still there.
    expect(link.isConnected).toBe(true);
  });
});

describe('an address that leads nowhere', () => {
  it('says so, and offers the way back, instead of showing the home page', async () => {
    for (const path of ['/nimporte', '/settings/nimporte']) {
      open({ type: 'human' }, path);
      expect(await screen.findByRole('heading', { name: en['notFound.title'] }), path).toBeTruthy();
      expect(screen.getByRole('link', { name: en['notFound.back'] }).getAttribute('href')).toBe('/');
      expect(document.querySelector('main[data-page="home"]'), path).toBeNull();
      expect(document.querySelector('main[data-page="settings"]'), path).toBeNull();
      cleanup();
    }
  });

  it('still opens the home page for the application’s own index file', async () => {
    open({ type: 'human' }, '/index.html');
    await waitFor(() => expect(window.location.pathname).toBe('/'));
    expect(screen.queryByRole('heading', { name: en['notFound.title'] })).toBeNull();
  });
});
