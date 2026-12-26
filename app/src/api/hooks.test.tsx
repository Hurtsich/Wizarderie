import { QueryClient, QueryClientProvider, useMutation, useQuery } from '@tanstack/react-query';
import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setStoredToken } from '../shell/browser';
import { api, ApiError } from './client';
import {
  invalidateForEvent,
  queryKeys,
  useAddRepo,
  useAllCards,
  useArchiveProject,
  useBoardStream,
  useConfig,
  useConsumption,
  useCreateProject,
  useDiagnostic,
  useHarnessSheets,
  useHome,
  useIncidents,
  useLinkProject,
  useLogbook,
  usePerformance,
  useProject,
  useRemoveRepo,
  useRepos,
  useSaveRole,
  useSaveSpec,
  useSetup,
  useSpec,
  useSpecVersion,
  useSpecVersions,
  useTimeline,
  useUpdateProject,
  useUpdateRepo,
} from './hooks';
import type { BoardEvent } from './types';

function event(kind: string, cardId: number | null = null, data: object = {}): BoardEvent {
  return { id: 7, at: 1000, actor: 'user', kind, card_id: cardId, data } as BoardEvent;
}

/** Every key in `keys` is cached, so that an invalidation shows on its state. */
function seeded(...keys: ReadonlyArray<readonly unknown[]>): QueryClient {
  const qc = new QueryClient();
  for (const key of keys) qc.setQueryData(key, []);
  return qc;
}

const invalidated = (qc: QueryClient, key: readonly unknown[]) =>
  qc.getQueryState(key)?.isInvalidated === true;

describe('useBoardStream', () => {
  const calls: string[] = [];

  /** The journal's reply to `tail=1`, and a stream that never ends. */
  function serve(journal: unknown[]) {
    calls.length = 0;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        calls.push(`${url.pathname}${url.search}`);
        if (url.pathname === '/api/events') {
          return new Response(JSON.stringify(journal), { status: 200 });
        }
        return new Response(new ReadableStream({ start() {} }), { status: 200 });
      }),
    );
  }

  function mount() {
    const qc = new QueryClient();
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={qc}>{children}</QueryClientProvider>
    );
    return renderHook(() => useBoardStream(true), { wrapper });
  }

  beforeEach(() => {
    setStoredToken('stream-token');
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t02_asks_the_tail_once_and_follows_from_that_id', async () => {
    serve([{ id: 4321, at: 1, actor: 'user', kind: 'card.created', data: {} }]);
    mount();
    await waitFor(() => expect(calls.some((call) => call.startsWith('/api/stream'))).toBe(true));
    expect(calls.filter((call) => call.startsWith('/api/events'))).toEqual(['/api/events?tail=1']);
    expect(calls.find((call) => call.startsWith('/api/stream'))).toBe('/api/stream?after=4321');
  });

  it('t02_follows_from_zero_on_an_empty_journal', async () => {
    serve([]);
    mount();
    await waitFor(() => expect(calls.some((call) => call.startsWith('/api/stream'))).toBe(true));
    expect(calls.find((call) => call.startsWith('/api/stream'))).toBe('/api/stream?after=0');
    expect(calls.filter((call) => call.startsWith('/api/events'))).toHaveLength(1);
  });

  it('t02_does_not_page_through_the_journal', async () => {
    // A full page would have made the old loop ask again.
    serve(Array.from({ length: 1000 }, (_, i) => ({ id: i + 1, at: 1, actor: 'user', kind: 'x.y', data: {} })));
    mount();
    await waitFor(() => expect(calls.some((call) => call.startsWith('/api/stream'))).toBe(true));
    expect(calls.filter((call) => call.startsWith('/api/events'))).toHaveLength(1);
    expect(calls.some((call) => call.includes('limit='))).toBe(false);
  });
});

describe('useBoardStream and a first load still in flight', () => {
  beforeEach(() => {
    setStoredToken('stream-token');
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  /** A server whose reply to `/api/home` under `hold` is the board before a change, kept until `release`. */
  function serve() {
    const server = {
      homeReads: 0,
      streams: 0,
      hold: true,
      release: () => {},
      emit: (() => {}) as (sent: BoardEvent) => void,
    };
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const { pathname } = new URL(String(input));
        if (pathname === '/api/events') return new Response('[]', { status: 200 });
        if (pathname === '/api/home') {
          server.homeReads += 1;
          if (!server.hold) return new Response('"after"', { status: 200 });
          server.hold = false;
          return new Promise<Response>((resolve) => {
            server.release = () => resolve(new Response('"before"', { status: 200 }));
          });
        }
        server.streams += 1;
        const body = new ReadableStream<Uint8Array>({
          start(controller) {
            server.emit = (e) =>
              controller.enqueue(new TextEncoder().encode(`id: ${e.id}\ndata: ${JSON.stringify(e)}\n\n`));
          },
        });
        return new Response(body, { status: 200 });
      }),
    );
    return server;
  }

  function mount(withHome: boolean) {
    const qc = new QueryClient();
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={qc}>{children}</QueryClientProvider>
    );
    const view = renderHook(
      ({ home }: { home: boolean }) => {
        useBoardStream(true);
        return useQuery({
          queryKey: queryKeys.home,
          queryFn: () => api<string>('GET', '/api/home'),
          enabled: home,
        }).data;
      },
      { wrapper, initialProps: { home: withHome } },
    );
    return { qc, ...view };
  }

  it('t04_a_load_that_left_before_the_cursor_was_read_is_read_again', async () => {
    const server = serve();
    const { result } = mount(true);
    // The stream is open, so the cursor is read; the first load has still not answered.
    await waitFor(() => expect(server.streams).toBe(1));
    server.release();
    await waitFor(() => expect(result.current).toBe('after'));
    expect(server.homeReads).toBe(2);
  });

  it('t04_a_load_still_in_flight_when_an_event_arrives_is_read_again', async () => {
    const server = serve();
    const { qc, result, rerender } = mount(false);
    await waitFor(() => expect(server.streams).toBe(1));
    // A page opened later: its first load is out when the stream speaks.
    rerender({ home: true });
    await waitFor(() => expect(server.homeReads).toBe(1));
    // Two events of a burst ask for one more read, not two.
    server.emit(event('card.moved', 1));
    server.emit({ ...event('card.moved', 1), id: 8 });
    await waitFor(() => expect(qc.getQueryState(queryKeys.home)?.isInvalidated).toBe(true));
    server.release();
    await waitFor(() => expect(result.current).toBe('after'));
    expect(server.homeReads).toBe(2);
    // The same query starting from nothing again is watched again.
    server.hold = true;
    void qc.resetQueries({ queryKey: queryKeys.home });
    await waitFor(() => expect(server.homeReads).toBe(3));
    server.emit({ ...event('card.moved', 1), id: 9 });
    await waitFor(() => expect(qc.getQueryState(queryKeys.home)?.isInvalidated).toBe(true));
    server.release();
    await waitFor(() => expect(result.current).toBe('after'));
    expect(server.homeReads).toBe(4);
  });
});

describe('invalidateForEvent', () => {
  it('t03_a_note_invalidates_the_notes_and_not_the_cards', () => {
    const qc = seeded(queryKeys.notes, queryKeys.cards(), queryKeys.home);
    invalidateForEvent(qc, event('note.added'));
    expect(invalidated(qc, queryKeys.notes)).toBe(true);
    expect(invalidated(qc, queryKeys.cards())).toBe(false);
    expect(invalidated(qc, queryKeys.home)).toBe(false);
  });

  it('t03_an_answered_request_invalidates_the_home_and_that_request', () => {
    const qc = seeded(queryKeys.home, queryKeys.request(5), queryKeys.notes);
    invalidateForEvent(qc, event('request.answered', 3));
    expect(invalidated(qc, queryKeys.home)).toBe(true);
    expect(invalidated(qc, queryKeys.request(5))).toBe(true);
    expect(invalidated(qc, queryKeys.notes)).toBe(false);
  });

  it('t03_a_read_mention_invalidates_the_home', () => {
    const qc = seeded(queryKeys.home, queryKeys.cards(), queryKeys.notes);
    invalidateForEvent(qc, event('mention.read'));
    expect(invalidated(qc, queryKeys.home)).toBe(true);
    expect(invalidated(qc, queryKeys.cards())).toBe(false);
    expect(invalidated(qc, queryKeys.notes)).toBe(false);
  });

  it('t03_a_setting_still_invalidates_the_reason_of_the_open_card_and_the_home', () => {
    const qc = seeded(queryKeys.home, queryKeys.cardWhy(9), queryKeys.settings);
    invalidateForEvent(qc, event('setting.changed'));
    expect(invalidated(qc, queryKeys.home)).toBe(true);
    expect(invalidated(qc, queryKeys.cardWhy(9))).toBe(true);
    expect(invalidated(qc, queryKeys.settings)).toBe(true);
  });

  it('t03_cards_runs_and_requests_invalidate_the_home_and_the_logbook_too', () => {
    for (const kind of ['card.moved', 'run.ended', 'request.asked']) {
      const qc = seeded(queryKeys.home, queryKeys.cards(), queryKeys.logbook(24), queryKeys.logbook(12));
      invalidateForEvent(qc, event(kind, 1));
      expect(invalidated(qc, queryKeys.home), kind).toBe(true);
      expect(invalidated(qc, queryKeys.cards()), kind).toBe(true);
      expect(invalidated(qc, queryKeys.logbook(24)), kind).toBe(true);
      expect(invalidated(qc, queryKeys.logbook(12)), kind).toBe(true);
    }
  });

  it('t03_a_note_or_a_mention_leaves_the_logbook_alone', () => {
    for (const kind of ['note.added', 'mention.read']) {
      const qc = seeded(queryKeys.logbook(24));
      invalidateForEvent(qc, event(kind));
      expect(invalidated(qc, queryKeys.logbook(24)), kind).toBe(false);
    }
  });
});

/** Every request of the hooks below: its method, its path and the body it sent. */
function recorder(reply: (method: string, path: string) => Response) {
  const calls: Array<{ method: string; path: string; body: unknown }> = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = new URL(String(input));
      const method = init?.method ?? 'GET';
      calls.push({
        method,
        path: `${url.pathname}${url.search}`,
        body: typeof init?.body === 'string' ? JSON.parse(init.body) : undefined,
      });
      return reply(method, url.pathname);
    }),
  );
  return calls;
}

function wrapper() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const Wrap = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={qc}>{children}</QueryClientProvider>
  );
  return { qc, Wrap };
}

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

describe('the projects hooks', () => {
  beforeEach(() => {
    window.sessionStorage.clear();
    setStoredToken('token');
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t02_each_reading_hook_calls_its_route', async () => {
    const calls = recorder(() => json({ complete: false, steps: [] }));
    const { Wrap } = wrapper();
    renderHook(
      () => {
        useProject('app');
        useSpec('app');
        useSpecVersions('app');
        useSpecVersion('app', 3);
        useSetup();
      },
      { wrapper: Wrap },
    );
    await waitFor(() => expect(calls.length).toBe(5));
    expect(calls.map((call) => `${call.method} ${call.path}`).sort()).toEqual([
      'GET /api/projects/app',
      'GET /api/projects/app/spec',
      'GET /api/projects/app/spec/versions',
      'GET /api/projects/app/spec/versions/3',
      'GET /api/setup',
    ]);
  });

  it('t02_a_hook_without_its_argument_asks_nothing', async () => {
    const calls = recorder(() => json({}));
    const { Wrap } = wrapper();
    renderHook(
      () => {
        useProject(null);
        useSpec(null);
        useSpecVersions(null);
        useSpecVersion('app', null);
        useSetup(false);
        useAllCards(false);
      },
      { wrapper: Wrap },
    );
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(calls).toEqual([]);
  });

  it('t02_each_writing_hook_sends_its_body_to_its_route', async () => {
    const calls = recorder(() => json({}));
    const { Wrap } = wrapper();
    const { result } = renderHook(
      () => ({
        create: useCreateProject(),
        update: useUpdateProject(),
        archive: useArchiveProject(),
        link: useLinkProject(),
        save: useSaveSpec(),
      }),
      { wrapper: Wrap },
    );
    await result.current.create.mutateAsync({ name: 'App', slug: 'app', repo: '/r' });
    await result.current.update.mutateAsync({ slug: 'app', patch: { description: 'd' } });
    await result.current.archive.mutateAsync({ slug: 'app', archived: true });
    await result.current.archive.mutateAsync({ slug: 'app', archived: false });
    await result.current.link.mutateAsync({ slug: 'app', to: 'lib', linked: true });
    await result.current.link.mutateAsync({ slug: 'app', to: 'lib', linked: false });
    await result.current.save.mutateAsync({ slug: 'app', text: 'T', base_version: 2, note: 'n' });
    expect(calls).toEqual([
      { method: 'POST', path: '/api/projects', body: { name: 'App', slug: 'app', repo: '/r' } },
      { method: 'PATCH', path: '/api/projects/app', body: { description: 'd' } },
      { method: 'POST', path: '/api/projects/app/archive', body: undefined },
      { method: 'POST', path: '/api/projects/app/unarchive', body: undefined },
      { method: 'PUT', path: '/api/projects/app/links/lib', body: undefined },
      { method: 'DELETE', path: '/api/projects/app/links/lib', body: undefined },
      { method: 'PUT', path: '/api/projects/app/spec', body: { text: 'T', base_version: 2, note: 'n' } },
    ]);
  });

  it('t02_a_stale_save_is_rejected_with_its_status_readable', async () => {
    recorder(() =>
      json({ error: { code: 'conflict', message: 'The specification moved.' } }, 409),
    );
    const { Wrap } = wrapper();
    const { result } = renderHook(() => useSaveSpec(), { wrapper: Wrap });
    const failure = await result.current
      .mutateAsync({ slug: 'app', text: 'T', base_version: 1, note: '' })
      .then(
        () => null,
        (error: unknown) => error,
      );
    expect(failure).toBeInstanceOf(ApiError);
    expect((failure as ApiError).status).toBe(409);
  });

  it('t02_all_cards_leaves_out_the_cards_of_an_archived_project', async () => {
    const card = (id: number, project_id: number) => ({ id, project_id });
    recorder((_method, path) =>
      path === '/api/projects'
        ? json([
            { id: 1, slug: 'a', archived_at: null },
            { id: 2, slug: 'b', archived_at: 5 },
          ])
        : json([card(10, 1), card(11, 2)]),
    );
    const { Wrap } = wrapper();
    const { result } = renderHook(() => useAllCards(), { wrapper: Wrap });
    await waitFor(() => expect(result.current.data).toBeDefined());
    expect(result.current.data?.map((c) => c.id)).toEqual([10]);
  });

  it('t02_the_setup_is_read_again_every_thirty_seconds_while_it_is_not_complete', async () => {
    recorder(() => json({ complete: false, steps: [] }));
    const { qc, Wrap } = wrapper();
    renderHook(() => useSetup(), { wrapper: Wrap });
    await waitFor(() => expect(qc.getQueryData(queryKeys.setup)).toBeDefined());
    const interval = (complete: boolean) => {
      const query = qc.getQueryCache().find({ queryKey: queryKeys.setup });
      query?.setData({ complete, steps: [] });
      const options = query?.observers[0]?.options.refetchInterval;
      return typeof options === 'function' ? options(query as never) : options;
    };
    expect(interval(false)).toBe(30_000);
    expect(interval(true)).toBe(false);
  });
});

describe('invalidateForEvent for the projects', () => {
  const keys = (slug: string) =>
    [
      queryKeys.projects,
      queryKeys.project(slug),
      queryKeys.project('other'),
      queryKeys.spec(slug),
      queryKeys.specVersions(slug),
      queryKeys.specVersion(slug, 2),
      queryKeys.spec('other'),
      queryKeys.setup,
      queryKeys.cards(),
      queryKeys.home,
    ] as const;
  const stale = (qc: QueryClient, slug: string) =>
    keys(slug)
      .filter((key) => invalidated(qc, key))
      .map((key) => key.join('/'));

  it('t03_a_project_change_invalidates_the_projects_alone', () => {
    for (const kind of [
      'project.updated',
      'project.archived',
      'project.unarchived',
      'project.linked',
      'project.unlinked',
    ]) {
      const qc = seeded(...keys('app'));
      invalidateForEvent(qc, event(kind, null, { slug: 'app' }));
      expect(stale(qc, 'app'), kind).toEqual(['projects', 'projects/app', 'projects/other']);
    }
  });

  it('t03_a_revised_specification_invalidates_that_project_its_text_and_its_versions', () => {
    const qc = seeded(...keys('app'));
    invalidateForEvent(qc, event('project.spec_revised', null, { slug: 'app', version: 3, note: '' }));
    expect(stale(qc, 'app')).toEqual([
      'projects/app',
      'spec/app',
      'spec/app/versions',
      'spec/app/versions/2',
    ]);
  });

  it('t03_the_installation_follows_a_role_a_created_project_and_a_resumed_harness', () => {
    for (const kind of ['role.saved', 'project.created', 'harness.resumed']) {
      const qc = seeded(...keys('app'));
      invalidateForEvent(qc, event(kind));
      expect(invalidated(qc, queryKeys.setup), kind).toBe(true);
      expect(invalidated(qc, queryKeys.spec('app')), kind).toBe(false);
    }
  });

  it('t03_a_card_update_invalidates_the_cards_and_not_the_projects', () => {
    const qc = seeded(...keys('app'), queryKeys.allCards);
    invalidateForEvent(qc, event('card.updated', 4));
    expect(invalidated(qc, queryKeys.cards())).toBe(true);
    expect(invalidated(qc, queryKeys.allCards)).toBe(true);
    expect(invalidated(qc, queryKeys.projects)).toBe(false);
    expect(invalidated(qc, queryKeys.setup)).toBe(false);
  });
});

describe('the hooks of a project\'s repositories', () => {
  let sent: Array<{ method: string; path: string; body: unknown }>;
  let qc: QueryClient;
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={qc}>{children}</QueryClientProvider>
  );

  beforeEach(() => {
    setStoredToken('repos-token');
    sent = [];
    qc = new QueryClient();
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        sent.push({
          method: init?.method ?? 'GET',
          path: new URL(String(input)).pathname,
          body: init?.body ? JSON.parse(String(init.body)) : undefined,
        });
        return new Response(JSON.stringify([]), { status: 200 });
      }),
    );
  });

  it('t01_each_hook_calls_its_route_with_its_body', async () => {
    const { result } = renderHook(
      () => ({ list: useRepos('app'), add: useAddRepo(), update: useUpdateRepo(), remove: useRemoveRepo() }),
      { wrapper },
    );
    await waitFor(() => expect(result.current.list.isSuccess).toBe(true));
    await result.current.add.mutateAsync({ slug: 'app', path: '/r/api', name: 'api', main_branch: 'dev' });
    await result.current.update.mutateAsync({ slug: 'app', name: 'api', patch: { verify_cmd: 'make' } });
    await result.current.remove.mutateAsync({ slug: 'app', name: 'api' });
    // A write invalidates the list, which the mounted hook reads again: only the first read is counted.
    expect(sent[0]).toEqual({ method: 'GET', path: '/api/projects/app/repos', body: undefined });
    expect(sent.filter((call) => call.method !== 'GET')).toEqual([
      { method: 'POST', path: '/api/projects/app/repos', body: { path: '/r/api', name: 'api', main_branch: 'dev' } },
      { method: 'PATCH', path: '/api/projects/app/repos/api', body: { verify_cmd: 'make' } },
      { method: 'DELETE', path: '/api/projects/app/repos/api', body: undefined },
    ]);
  });

  it('t01_the_three_kinds_invalidate_that_projects_repositories_and_nothing_else', () => {
    for (const kind of ['project.repo_added', 'project.repo_updated', 'project.repo_removed']) {
      const others = [
        queryKeys.repos('other'),
        queryKeys.projects,
        queryKeys.project('app'),
        queryKeys.spec('app'),
        queryKeys.cards(),
        queryKeys.setup,
      ];
      const seed = seeded(queryKeys.repos('app'), ...others);
      invalidateForEvent(seed, event(kind, null, { slug: 'app', name: 'api' }));
      expect(invalidated(seed, queryKeys.repos('app')), kind).toBe(true);
      for (const key of others) expect(invalidated(seed, key), `${kind} ${key.join('/')}`).toBe(false);
    }
  });
});

describe('the settings and operations hooks', () => {
  let sent: Array<{ method: string; url: string; body: unknown }>;
  let qc: QueryClient;
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={qc}>{children}</QueryClientProvider>
  );

  beforeEach(() => {
    setStoredToken('ops-token');
    sent = [];
    qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const parsed = new URL(String(input));
        sent.push({
          method: init?.method ?? 'GET',
          url: `${parsed.pathname}${parsed.search}`,
          body: init?.body ? JSON.parse(String(init.body)) : undefined,
        });
        return new Response(JSON.stringify([]), { status: 200 });
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t02_each_hook_asks_its_route_with_its_parameters', async () => {
    const { result } = renderHook(
      () => ({
        harnesses: useHarnessSheets(),
        incidents: useIncidents(),
        consumption: useConsumption(7),
        performance: usePerformance(30),
        diagnostic: useDiagnostic(),
        config: useConfig(),
        saveRole: useSaveRole(),
      }),
      { wrapper },
    );

    await waitFor(() => expect(result.current.config.isSuccess).toBe(true));
    await result.current.saveRole.mutateAsync({
      name: 'worker',
      body: {
        active: true,
        duty: 'work',
        harness: 'claude-code',
        max_instances: 2,
        network: 'none',
        sandbox: 'enforced',
      },
    });

    const gets = sent.filter((c) => c.method === 'GET').map((c) => c.url);
    expect(gets).toContain('/api/ops/harnesses');
    expect(gets).toContain('/api/ops/incidents');
    const tz = -new Date().getTimezoneOffset();
    expect(gets).toContain(`/api/ops/consumption?days=7&tz_offset=${tz}`);
    expect(gets).toContain(`/api/ops/performance?days=30&tz_offset=${tz}`);
    expect(gets).toContain('/api/ops/diagnostic');
    expect(gets).toContain('/api/config');
    expect(sent.find((c) => c.method === 'PUT')).toEqual({
      method: 'PUT',
      url: '/api/roles/worker',
      body: {
        active: true,
        duty: 'work',
        harness: 'claude-code',
        max_instances: 2,
        network: 'none',
        sandbox: 'enforced',
      },
    });
  });

  it('t02_events_invalidate_the_expected_operations_queries', () => {
    const qcRun = seeded(
      queryKeys.opsIncidents,
      queryKeys.opsConsumption(7),
      queryKeys.opsPerformance(30),
      queryKeys.opsHarnesses,
    );
    invalidateForEvent(qcRun, event('run.ended', 1));
    expect(invalidated(qcRun, queryKeys.opsIncidents)).toBe(true);
    expect(invalidated(qcRun, queryKeys.opsConsumption(7))).toBe(true);
    expect(invalidated(qcRun, queryKeys.opsPerformance(30))).toBe(true);
    expect(invalidated(qcRun, queryKeys.opsHarnesses)).toBe(true);

    const qcQuota = seeded(
      queryKeys.opsHarnesses,
      queryKeys.opsConsumption(1),
      queryKeys.opsIncidents,
      queryKeys.opsPerformance(30),
    );
    invalidateForEvent(qcQuota, event('harness.quota'));
    expect(invalidated(qcQuota, queryKeys.opsHarnesses)).toBe(true);
    expect(invalidated(qcQuota, queryKeys.opsConsumption(1))).toBe(true);
    expect(invalidated(qcQuota, queryKeys.opsIncidents)).toBe(true);
    expect(invalidated(qcQuota, queryKeys.opsPerformance(30))).toBe(false);

    const qcRole = seeded(queryKeys.roles, queryKeys.opsHarnesses, queryKeys.opsConsumption(7));
    invalidateForEvent(qcRole, event('role.saved'));
    expect(invalidated(qcRole, queryKeys.roles)).toBe(true);
    expect(invalidated(qcRole, queryKeys.opsHarnesses)).toBe(true);
    expect(invalidated(qcRole, queryKeys.opsConsumption(7))).toBe(false);
  });

  it('t02_timeline_pages_backwards_with_last_id_and_deduplicates', async () => {
    const firstPage = Array.from({ length: 100 }, (_, i) => ({
      id: 200 - i,
      at: 1000 - i,
      actor: 'user',
      kind: 'card.created',
      card_id: null,
      data: {},
    }));
    const secondPage = [
      // Duplicate of the last id from page 1, plus an older event.
      { id: 101, at: 901, actor: 'user', kind: 'card.created', card_id: null, data: {} },
      { id: 100, at: 900, actor: 'user', kind: 'card.created', card_id: null, data: {} },
    ];

    const calls: string[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const parsed = new URL(String(input));
        const url = `${parsed.pathname}${parsed.search}`;
        calls.push(url);
        const page = parsed.searchParams.has('before') ? secondPage : firstPage;
        return new Response(JSON.stringify(page), { status: 200 });
      }),
    );

    const { result } = renderHook(() => useTimeline({ kind: 'card.' }), { wrapper });
    await waitFor(() => expect(result.current.events).toHaveLength(100));
    expect(result.current.hasOlder).toBe(true);

    await result.current.fetchOlder();
    await waitFor(() => expect(result.current.events).toHaveLength(101));

    expect(calls[0]).toBe('/api/events?kind=card.&limit=100');
    expect(calls[1]).toBe('/api/events?kind=card.&before=101&limit=100');
    expect(result.current.events.map((e) => e.id).filter((id) => id === 101)).toHaveLength(1);
    expect(result.current.events[result.current.events.length - 1].id).toBe(100);
  });
});

describe('the home and the logbook under a burst of events (plan §10.4)', () => {
  beforeEach(() => {
    setStoredToken('stream-token');
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  /** A board that counts the reads of the home and of the logbook, and speaks when `emit` is called. */
  async function live() {
    const reads = { home: 0, logbook: 0 };
    let push: ((bytes: Uint8Array) => void) | null = null;
    let id = 0;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const { pathname } = new URL(String(input));
        if (pathname === '/api/events') return new Response('[]', { status: 200 });
        if (pathname === '/api/stream') {
          const body = new ReadableStream<Uint8Array>({
            start(controller) {
              push = (bytes) => controller.enqueue(bytes);
            },
          });
          return new Response(body, { status: 200 });
        }
        if (pathname === '/api/home') reads.home += 1;
        if (pathname === '/api/logbook') reads.logbook += 1;
        return new Response('{}', { status: 200 });
      }),
    );
    const { qc, Wrap } = wrapper();
    const view = renderHook(
      () => {
        useBoardStream(true);
        useHome();
        useLogbook(24);
        return useMutation({ mutationFn: (fails: boolean) => (fails ? Promise.reject(new Error('no')) : Promise.resolve()) });
      },
      { wrapper: Wrap },
    );
    await waitFor(() => expect(push).not.toBeNull());
    await new Promise((resolve) => setTimeout(resolve, 20));
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    reads.home = 0;
    reads.logbook = 0;
    const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
    const emit = async (kind = 'card.moved') => {
      id += 1;
      const sent = { ...event(kind, 1), id };
      push?.(new TextEncoder().encode(`id: ${id}\ndata: ${JSON.stringify(sent)}\n\n`));
      await pass(0);
    };
    return { qc, reads, emit, pass, ...view };
  }

  it('reads_once_at_once_then_once_at_the_end_of_a_burst', async () => {
    const { reads, emit, pass } = await live();
    for (let i = 0; i < 6; i++) {
      await emit();
      await pass(150);
    }
    expect(reads).toEqual({ home: 1, logbook: 1 });
    await pass(10_000);
    expect(reads).toEqual({ home: 2, logbook: 2 });
    await pass(30_000);
    expect(reads).toEqual({ home: 2, logbook: 2 });
  });

  it('reads_a_lone_event_once', async () => {
    const { reads, emit, pass } = await live();
    await emit();
    await pass(30_000);
    expect(reads).toEqual({ home: 1, logbook: 1 });
  });

  it('reads_at_most_once_a_window_while_the_events_go_on', async () => {
    const { reads, emit, pass } = await live();
    for (let i = 0; i < 35; i++) {
      await emit();
      await pass(1_000);
    }
    // At 0, 10, 20 and 30 s.
    expect(reads).toEqual({ home: 4, logbook: 4 });
    await pass(20_000);
    expect(reads).toEqual({ home: 5, logbook: 5 });
  });

  it('counts_the_window_of_the_home_and_of_the_logbook_apart', async () => {
    const { reads, emit, pass } = await live();
    await emit('mention.read');
    await pass(1_000);
    await emit();
    expect(reads).toEqual({ home: 1, logbook: 1 });
  });

  it('reads_at_once_what_a_gesture_of_this_page_changed_done_or_refused', async () => {
    const { reads, emit, pass, result } = await live();
    await emit();
    await pass(1_000);
    await act(async () => {
      result.current.mutate(false);
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(reads).toEqual({ home: 2, logbook: 2 });
    await act(async () => {
      result.current.mutate(true);
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(reads).toEqual({ home: 3, logbook: 3 });
  });

  it('keeps_no_read_waiting_once_the_page_stops_following', async () => {
    const { qc, emit, pass, unmount } = await live();
    await emit();
    await emit();
    unmount();
    const invalidate = vi.spyOn(qc, 'invalidateQueries');
    await pass(30_000);
    expect(invalidate).not.toHaveBeenCalled();
  });
});
