import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { BrowserRouter, Link, MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Actor, NewSpec, Project, ProjectPatch, Repository, Spec } from '../api/types';
import { setLocale } from '../i18n';
import { setStoredToken } from '../shell/browser';
import { ProjectPage } from './ProjectPage';

const NOW = 1_700_000_000_000;

function project(over: Partial<Project> = {}): Project {
  return {
    id: 1,
    slug: 'alpha',
    name: 'Alpha',
    repo: '/repos/alpha',
    main_branch: 'main',
    verify_cmd: null,
    created_at: NOW,
    archived_at: null,
    description: 'The first app',
    status: 'active',
    spec_version: 0,
    builds_on: [],
    used_by: ['gamma'], merge_mode: 'local',
    ...over,
  };
}

function spec(version: number, text: string, author = 'user', note = ''): Spec {
  return { project: 'alpha', version, text, note, author, created_at: NOW + version * 60_000 };
}

/** What the fake server holds: the project, the versions of its specification and what it was sent. */
interface Rig {
  project: Project;
  versions: Spec[];
  others: Project[];
  puts: NewSpec[];
  patches: ProjectPatch[];
  links: string[];
  /** Every request that is not a read, as `METHOD /path`. */
  writes: string[];
  repos: Repository[];
  /** Who `/api/whoami` answers: the actor the page is drawn for. */
  who: Actor;
  /** A refusal for the next write to this route, `[status, message]`. */
  refuse: Record<string, [number, string] | undefined>;
}
let rig: Rig;
let client: QueryClient;

const fetchedPaths = () =>
  vi.mocked(fetch).mock.calls.map(([input]) => new URL(String(input)).pathname);
const current = () => rig.versions[rig.versions.length - 1] ?? spec(0, '');

function draw(actor: Actor = { type: 'human' }) {
  rig.who = actor;
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={['/projects/alpha']}>
        <Routes>
          <Route path="/projects/:slug" element={<ProjectPage actor={actor} />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

/** Somebody else saves a version, and the stream tells the page (what the stream's handler invalidates). */
async function savedByAnother(version: number, text: string, author = 'lead', note = '') {
  rig.versions.push(spec(version, text, author, note));
  rig.project = { ...rig.project, spec_version: version };
  await act(async () => {
    await client.invalidateQueries({ queryKey: ['spec', 'alpha'] });
    await client.invalidateQueries({ queryKey: ['projects', 'alpha'] });
  });
}

beforeEach(() => {
  setLocale('en');
  setStoredToken('user-token');
  rig = {
    project: project(),
    versions: [],
    others: [project({ id: 2, slug: 'beta', name: 'Beta', used_by: [], merge_mode: 'local' }), project({ id: 3, slug: 'gamma', name: 'Gamma', used_by: [], merge_mode: 'local' })],
    puts: [],
    patches: [],
    links: [],
    writes: [],
    repos: [],
    who: { type: 'human' },
    refuse: {},
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = new URL(String(input));
      const method = init?.method ?? 'GET';
      const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
      if (method !== 'GET') rig.writes.push(`${method} ${url.pathname}`);
      const refused = rig.refuse[`${method} ${url.pathname}`];
      if (refused) {
        rig.refuse[`${method} ${url.pathname}`] = undefined;
        return json({ error: { code: 'refused', message: refused[1] } }, refused[0]);
      }
      const path = url.pathname;
      if (path === '/api/whoami') return json(rig.who);
      // Another project the page can be led to: its own page, with nothing written yet.
      const other = /^\/api\/projects\/(beta|gamma)(\/spec)?$/.exec(path);
      if (other) {
        return json(other[2] ? { ...spec(0, ''), project: other[1] } : rig.others.find((p) => p.slug === other[1]));
      }
      if (path === '/api/projects/alpha/repos') return json(rig.repos);
      if (path === '/api/projects') return json([rig.project, ...rig.others]);
      if (path === '/api/projects/alpha' && method === 'PATCH') {
        const patch = JSON.parse(String(init?.body)) as ProjectPatch;
        rig.patches.push(patch);
        rig.project = { ...rig.project, ...(patch.status ? { status: patch.status } : {}), ...(patch.description != null ? { description: patch.description } : {}) };
        return json(rig.project);
      }
      if (path === '/api/projects/alpha') return json(rig.project);
      const linked = /^\/api\/projects\/alpha\/links\/(.+)$/.exec(path);
      if (linked) {
        rig.links.push(`${method} ${linked[1]}`);
        rig.project = {
          ...rig.project,
          builds_on: method === 'PUT' ? [...rig.project.builds_on, linked[1]] : rig.project.builds_on.filter((s) => s !== linked[1]),
        };
        return json(rig.project);
      }
      if (path === '/api/projects/alpha/spec' && method === 'PUT') {
        const body = JSON.parse(String(init?.body)) as NewSpec;
        rig.puts.push(body);
        if (body.base_version !== current().version) {
          return json({ error: { code: 'conflict', message: 'the specification changed' } }, 409);
        }
        const saved = spec(body.base_version + 1, body.text, 'user', body.note ?? '');
        rig.versions.push(saved);
        rig.project = { ...rig.project, spec_version: saved.version };
        return json(saved);
      }
      if (path === '/api/projects/alpha/spec') return json(current());
      if (path === '/api/projects/alpha/spec/versions') {
        return json(
          [...rig.versions].reverse().map(({ version, note, author, created_at }) => ({ version, note, author, created_at })),
        );
      }
      const one = /^\/api\/projects\/alpha\/spec\/versions\/(\d+)$/.exec(path);
      if (one) return json(rig.versions[Number(one[1]) - 1]);
      return json([]);
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** Opens the editor on the current text. */
async function openEditor(label: RegExp | string = 'Edit') {
  fireEvent.click(await screen.findByRole('button', { name: label }));
  return (await screen.findByLabelText(/^Specification \(Markdown\)/)) as HTMLTextAreaElement;
}

describe('ProjectPage header', () => {
  it('t03_the_leads_select_of_a_status_has_no_done_and_the_users_has', async () => {
    draw({ type: 'lead' });
    const select = (await screen.findByLabelText('Status')) as HTMLSelectElement;
    expect([...select.options].map((o) => o.value)).toEqual(['scoping', 'active']);
    cleanup();
    draw({ type: 'human' });
    const user = (await screen.findByLabelText('Status')) as HTMLSelectElement;
    expect([...user.options].map((o) => o.value)).toEqual(['scoping', 'active', 'done']);
    fireEvent.change(user, { target: { value: 'done' } });
    await waitFor(() => expect(rig.patches).toEqual([{ status: 'done' }]));
  });

  it('t03_a_refusal_of_the_server_is_shown_under_the_field', async () => {
    rig.refuse['PATCH /api/projects/alpha'] = [403, 'only the user may do that'];
    draw({ type: 'human' });
    const select = await screen.findByLabelText('Status');
    fireEvent.change(select, { target: { value: 'scoping' } });
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toBe('only the user may do that');
    expect(alert.closest('[data-field]')?.getAttribute('data-field')).toBe('status');
  });

  it('t03_the_description_is_saved_by_the_lead_and_a_name_is_the_users', async () => {
    draw({ type: 'lead' });
    const description = (await screen.findByLabelText(/^Description/)) as HTMLInputElement;
    fireEvent.change(description, { target: { value: 'A new line' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(rig.patches).toEqual([{ description: 'A new line' }]));
    // The name, the branch and the check command are the user's: the lead reads them as text.
    expect(screen.queryByLabelText('Name')).toBeNull();
    expect(screen.queryByLabelText('Check command', { selector: '[data-field="verify"] input' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Archive the project' })).toBeNull();
  });

  it('t03_used_by_is_read_only_and_builds_on_is_edited_at_once', async () => {
    rig.project = project({ builds_on: ['beta'] });
    rig.others = [project({ id: 2, slug: 'beta', name: 'Beta', used_by: [], merge_mode: 'local' }), project({ id: 3, slug: 'gamma', name: 'Gamma', used_by: [], merge_mode: 'local' })];
    const { container } = draw({ type: 'human' });
    await screen.findByText('Used by');
    const usedBy = container.querySelector('[data-used-by]') as HTMLElement;
    expect(usedBy.textContent).toBe('gamma');
    expect(usedBy.querySelector('button, select, input')).toBeNull();
    // Builds on: a chip with its remove button, and a select of the projects not yet linked.
    const chip = container.querySelector('[data-builds-on="beta"]') as HTMLElement;
    const picker = screen.getByLabelText('Build on another project') as HTMLSelectElement;
    expect([...picker.options].map((o) => o.value)).toEqual(['', 'gamma']);
    fireEvent.change(picker, { target: { value: 'gamma' } });
    await waitFor(() => expect(rig.links).toEqual(['PUT gamma']));
    fireEvent.click(within(chip).getByRole('button', { name: 'Stop building on beta' }));
    await waitFor(() => expect(rig.links).toEqual(['PUT gamma', 'DELETE beta']));
  });

  it('t03_an_agent_reads_everything_and_changes_nothing', async () => {
    draw({ type: 'agent', role: 'worker', instance: 1, run: 1, card: 1, kind: 'work', harness: 'fake' });
    await screen.findByText('The first app');
    expect(screen.queryByRole('combobox')).toBeNull();
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(screen.queryByRole('button', { name: /Write the first version|Edit/ })).toBeNull();
  });

  it('t03_an_unknown_project_says_so', async () => {
    // The list holds no `alpha`: nothing is asked of its own address.
    rig.project = project({ id: 7, slug: 'elsewhere', name: 'Elsewhere' });
    draw();
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('No such project.'));
    expect(fetchedPaths()).not.toContain('/api/projects/alpha');
    expect(fetchedPaths()).not.toContain('/api/projects/alpha/spec');
  });
});

describe('ProjectPage, with no check command', () => {
  it('says_that_cards_are_merged_with_no_verification', async () => {
    draw();
    expect(await screen.findByText('None: cards are merged with no verification.', { selector: '[data-unchecked]' })).toBeTruthy();
  });
});

describe('ProjectPage specification', () => {
  it('t04_saving_sends_the_text_the_note_and_the_version_the_editor_started_from', async () => {
    rig.versions = [spec(1, 'first\ntext')];
    rig.project = project({ spec_version: 1 });
    draw();
    const area = await openEditor();
    expect(area.value).toBe('first\ntext');
    fireEvent.change(area, { target: { value: 'first\ntext\nmore' } });
    fireEvent.change(screen.getByLabelText(/^What changed/), { target: { value: 'adds more' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save as version 2' }));
    await waitFor(() => expect(rig.puts).toEqual([{ text: 'first\ntext\nmore', note: 'adds more', base_version: 1 }]));
    // The editor closes on the saved text.
    await screen.findByText(/first text more/);
    expect(screen.queryByLabelText(/^Specification \(Markdown\)/)).toBeNull();
  });

  it('t04_a_first_version_is_saved_from_version_zero_and_an_unchanged_draft_cannot_be_saved', async () => {
    draw();
    const area = await openEditor('Write the first version');
    const save = screen.getByRole('button', { name: 'Save as version 1' }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    fireEvent.change(area, { target: { value: '# Spec' } });
    expect(save.disabled).toBe(false);
    fireEvent.click(save);
    await waitFor(() => expect(rig.puts).toEqual([{ text: '# Spec', note: '', base_version: 0 }]));
  });

  it('t05_the_version_moves_under_an_open_draft_the_banner_shows_the_others_change', async () => {
    rig.versions = [spec(1, 'one\ntwo\nthree')];
    rig.project = project({ spec_version: 1 });
    draw();
    const area = await openEditor();
    fireEvent.change(area, { target: { value: 'one\ntwo\nthree\nmy line' } });
    expect(screen.queryByRole('alert')).toBeNull();

    await savedByAnother(2, 'one\nTWO\nthree', 'lead', 'fixes two');
    const banner = await screen.findByRole('alert');
    expect(banner.textContent).toContain('Lead saved version 2 while you were editing');
    expect(banner.textContent).toContain('started from version 1');
    expect(banner.textContent).toContain('fixes two');
    // Their change since the base: two removed, TWO added.
    expect(banner.querySelector('[data-diff-line="removed"]')?.textContent).toContain('two');
    expect(banner.querySelector('[data-diff-line="added"]')?.textContent).toContain('TWO');
    // Saving is disabled; the draft is intact.
    const save = screen.getByRole('button', { name: /^Save as version/ }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    expect((screen.getByLabelText(/^Specification \(Markdown\)/) as HTMLTextAreaElement).value).toBe('one\ntwo\nthree\nmy line');

    // « I carried it over »: the base is now the current version, saving is allowed, the draft is still there.
    fireEvent.click(screen.getByRole('button', { name: 'I carried it over' }));
    expect(screen.queryByRole('alert')).toBeNull();
    const again = screen.getByRole('button', { name: 'Save as version 3' }) as HTMLButtonElement;
    expect(again.disabled).toBe(false);
    expect((screen.getByLabelText(/^Specification \(Markdown\)/) as HTMLTextAreaElement).value).toBe('one\ntwo\nthree\nmy line');
    fireEvent.click(again);
    await waitFor(() => expect(rig.puts).toEqual([{ text: 'one\ntwo\nthree\nmy line', note: '', base_version: 2 }]));
  });

  it('t06_a_save_answered_409_shows_the_banner_and_dropping_closes_on_the_current_text', async () => {
    rig.versions = [spec(1, 'one')];
    rig.project = project({ spec_version: 1 });
    draw();
    const area = await openEditor();
    fireEvent.change(area, { target: { value: 'one\nmine' } });
    // The page has not heard of the other's version (the stream is late): the save is refused.
    rig.versions.push(spec(2, 'one\ntheirs', 'lead'));
    fireEvent.click(screen.getByRole('button', { name: 'Save as version 2' }));
    const banner = await screen.findByRole('alert');
    await waitFor(() => expect(banner.textContent).toContain('Lead saved version 2'));
    expect((screen.getByRole('button', { name: /^Save as version/ }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByLabelText(/^Specification \(Markdown\)/) as HTMLTextAreaElement).value).toBe('one\nmine');

    fireEvent.click(screen.getByRole('button', { name: 'Drop my changes' }));
    expect(screen.queryByLabelText(/^Specification \(Markdown\)/)).toBeNull();
    const shown = await screen.findByText(/one theirs/);
    expect(shown.closest('[data-spec-text]')).not.toBeNull();
    expect(screen.queryByText(/mine/)).toBeNull();
  });

  it('t06_a_dirty_draft_asks_before_a_link_is_followed', async () => {
    rig.versions = [spec(1, 'one')];
    rig.project = project({ spec_version: 1 });
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    const { container } = draw();
    const area = await openEditor();
    const link = container.querySelector('[data-used-by] a') as HTMLAnchorElement;
    fireEvent.change(area, { target: { value: 'one\nmore' } });
    fireEvent.click(link);
    expect(confirm).toHaveBeenCalledTimes(1);
    // Declined: the page stays on the project, the draft intact.
    expect(screen.getByRole('heading', { level: 2 }).textContent).toBe('Alpha');
    expect((screen.getByLabelText(/^Specification \(Markdown\)/) as HTMLTextAreaElement).value).toBe('one\nmore');
  });
});

describe('ProjectPage draft and the browser history', () => {
  const position = () => (window.history.state as { idx: number } | null)?.idx;
  const path = () => window.location.pathname;
  const value = () => (screen.getByLabelText(/^Specification \(Markdown\)/) as HTMLTextAreaElement).value;

  // Listens before the guard does, which stops the event it refuses from reaching a later listener.
  let pops = 0;
  const count = () => pops++;
  beforeEach(() => window.addEventListener('popstate', count, true));
  afterEach(() => window.removeEventListener('popstate', count, true));

  /** Moves as the browser's buttons do, and waits for the `popstate` events it ends on. */
  async function traverse(steps: number, events = 1) {
    const last = pops + events;
    await act(async () => {
      window.history.go(steps);
      await waitFor(() => expect(pops).toBe(last));
    });
  }

  /** The history `gamma, beta, alpha (shown), gamma, beta`, numbered as the router numbers it. */
  async function drawAmongEntries() {
    window.history.pushState({ idx: 0 }, '', '/projects/gamma');
    window.history.pushState({ idx: 1 }, '', '/projects/beta');
    window.history.pushState({ idx: 2 }, '', '/projects/alpha');
    window.history.pushState({ idx: 3 }, '', '/projects/gamma');
    window.history.pushState({ idx: 4 }, '', '/projects/beta');
    await traverse(-2);
    drawInBrowser();
  }

  function drawInBrowser() {
    rig.versions = [spec(1, 'one')];
    rig.project = project({ spec_version: 1 });
    client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <BrowserRouter>
          <Link to="/projects/alpha?again">this page again</Link>
          <Routes>
            <Route path="/projects/:slug" element={<ProjectPage actor={{ type: 'human' }} />} />
          </Routes>
        </BrowserRouter>
      </QueryClientProvider>,
    );
  }

  async function write() {
    fireEvent.change(await openEditor(), { target: { value: 'one\nmine' } });
  }

  it('back_and_forward_ask_and_a_refusal_keeps_the_address_the_text_and_the_place', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    await drawAmongEntries();
    await write();
    // Listens after the guard, as the router would have to: a refused step is not heard, only the return is.
    const heard: string[] = [];
    const hear = () => heard.push(path());
    window.addEventListener('popstate', hear, true);
    for (const [asked, steps] of [-1, 1, -2, 2].entries()) {
      // The step, then the way back.
      await traverse(steps, 2);
      expect(confirm).toHaveBeenCalledTimes(asked + 1);
      expect([path(), position()]).toEqual(['/projects/alpha', 2]);
      expect(value()).toBe('one\nmine');
    }
    window.removeEventListener('popstate', hear, true);
    expect(heard).toEqual(Array(4).fill('/projects/alpha'));
  });

  it('a_step_accepted_leaves_once', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(true);
    await drawAmongEntries();
    await write();
    await traverse(-1);
    await waitFor(() => expect(screen.getByRole('heading', { level: 2 }).textContent).toBe('Beta'));
    expect([path(), position()]).toEqual(['/projects/beta', 1]);
    expect(confirm).toHaveBeenCalledTimes(1);
    await traverse(-1);
    expect(confirm).toHaveBeenCalledTimes(1);
  });

  it('nothing_is_asked_of_an_unchanged_text', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    await drawAmongEntries();
    await openEditor();
    await traverse(-1);
    expect([path(), position()]).toEqual(['/projects/beta', 1]);
    expect(confirm).not.toHaveBeenCalled();
  });

  it('another_entry_of_the_same_page_keeps_the_draft_and_becomes_the_place_to_stay', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(true);
    await drawAmongEntries();
    await write();
    // Followed to the page already shown: a new entry, the fourth, and what was ahead is gone.
    fireEvent.click(screen.getByRole('link', { name: 'this page again' }));
    expect([path(), position()]).toEqual(['/projects/alpha', 3]);
    confirm.mockClear().mockReturnValue(false);
    await traverse(-2, 2);
    expect([path(), position()]).toEqual(['/projects/alpha', 3]);
    await traverse(-1);
    expect([path(), position()]).toEqual(['/projects/alpha', 2]);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(value()).toBe('one\nmine');
    await traverse(-1, 2);
    expect([path(), position()]).toEqual(['/projects/alpha', 2]);
  });

  it('a_refused_step_to_an_entry_the_router_did_not_number_puts_the_address_back', async () => {
    vi.spyOn(window, 'confirm').mockReturnValue(false);
    window.history.pushState(null, '', '/projects/beta');
    window.history.pushState({ idx: 1 }, '', '/projects/alpha');
    drawInBrowser();
    await write();
    await traverse(-1);
    expect([path(), position()]).toEqual(['/projects/alpha', 1]);
    expect(value()).toBe('one\nmine');
  });
});

describe('ProjectPage history', () => {
  beforeEach(() => {
    rig.versions = [spec(1, 'a\nb', 'user', 'first'), spec(2, 'a\nb\nc', 'lead', 'adds c'), spec(3, 'a\nc', 'user', 'drops b')];
    rig.project = project({ spec_version: 3 });
  });

  it('t07_the_history_newest_first_and_a_version_opens_on_what_changed_in_it', async () => {
    const { container } = draw();
    await screen.findByText('drops b');
    const rows = [...container.querySelectorAll('[data-version]')].map((r) => r.getAttribute('data-version'));
    expect(rows).toEqual(['3', '2', '1']);
    const row = (n: number) => container.querySelector(`[data-version="${n}"]`) as HTMLElement;
    expect(row(3).textContent).toContain('Current');

    // Version 2 against version 1: `c` added.
    fireEvent.click(within(row(2)).getByRole('button', { name: 'Version 2' }));
    await within(row(2)).findByText('Against version 1.');
    expect([...row(2).querySelectorAll('[data-diff-line]')].map((l) => l.getAttribute('data-diff-line'))).toEqual(['same', 'same', 'added']);

    // The first against nothing: every line added.
    fireEvent.click(within(row(1)).getByRole('button', { name: 'Version 1' }));
    await within(row(1)).findByText(/first version/);
    expect([...row(1).querySelectorAll('[data-diff-line]')].map((l) => l.getAttribute('data-diff-line'))).toEqual(['added', 'added']);

    // A switch to the whole text.
    fireEvent.click(within(row(1)).getByRole('button', { name: 'Show the whole text' }));
    expect(row(1).querySelector('[data-version-text]')?.textContent).toContain('a');
    expect(row(1).querySelector('[data-diff]')).toBeNull();
  });

  it('t07_restore_is_not_offered_on_the_current_version_and_sends_the_old_text_with_its_note', async () => {
    const { container } = draw();
    await screen.findByText('drops b');
    const row = (n: number) => container.querySelector(`[data-version="${n}"]`) as HTMLElement;
    fireEvent.click(within(row(3)).getByRole('button', { name: 'Version 3' }));
    await within(row(3)).findByText('Against version 2.');
    expect(within(row(3)).queryByRole('button', { name: /^Restore/ })).toBeNull();

    fireEvent.click(within(row(2)).getByRole('button', { name: 'Version 2' }));
    fireEvent.click(await within(row(2)).findByRole('button', { name: 'Restore version 2' }));
    await waitFor(() =>
      expect(rig.puts).toEqual([{ text: 'a\nb\nc', note: 'restores version 2', base_version: 3 }]),
    );
    // A version 4 is on top of the history.
    await waitFor(() => expect(container.querySelector('[data-version="4"]')).not.toBeNull());
  });

  it('t07_restore_is_not_offered_on_an_archived_project', async () => {
    rig.project = project({ spec_version: 3, archived_at: NOW + 1 });
    const { container } = draw();
    await screen.findByText('drops b');
    fireEvent.click(within(container.querySelector('[data-version="1"]') as HTMLElement).getByRole('button', { name: 'Version 1' }));
    await screen.findByText(/first version/);
    expect(screen.queryByRole('button', { name: /^Restore/ })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
  });

  it('t07_a_restore_refused_as_stale_is_shown', async () => {
    rig.refuse['PUT /api/projects/alpha/spec'] = [409, 'the specification changed since version 3'];
    const { container } = draw();
    await screen.findByText('drops b');
    const row = container.querySelector('[data-version="1"]') as HTMLElement;
    fireEvent.click(within(row).getByRole('button', { name: 'Version 1' }));
    fireEvent.click(await within(row).findByRole('button', { name: 'Restore version 1' }));
    const alert = await within(row).findByRole('alert');
    expect(alert.textContent).toBe('the specification changed since version 3');
  });
});

describe('ProjectPage text', () => {
  it('t08_a_specification_holding_raw_html_shows_it_as_text', async () => {
    rig.versions = [spec(1, 'Hello <script>window.__x = 1</script> <b>bold</b>\n\n<img src=x onerror="window.__y = 1">')];
    rig.project = project({ spec_version: 1 });
    const { container } = draw();
    await screen.findByText(/Hello/);
    const text = container.querySelector('[data-spec-text]') as HTMLElement;
    expect(text.textContent).toContain('<script>window.__x = 1</script>');
    expect(text.textContent).toContain('<b>bold</b>');
    expect(text.querySelector('script, b, img')).toBeNull();
  });
});

// Both projects are on `main`, with no check command: a draft keyed on the value alone would survive the change.
describe('ProjectPage from one project to the next', () => {
  beforeEach(() => {
    rig.others = [project({ id: 3, slug: 'gamma', name: 'Gamma', description: 'The third app', used_by: [], merge_mode: 'local' })];
  });

  async function goToGamma(container: HTMLElement) {
    fireEvent.click(container.querySelector('[data-used-by] a') as HTMLAnchorElement);
    await screen.findByRole('heading', { level: 2, name: 'Gamma' });
  }

  const writtenToGamma = () => rig.writes.filter((write) => write.includes('/api/projects/gamma'));

  it('c3401_a_draft_of_the_header_does_not_follow_to_the_next_project', async () => {
    const { container } = draw();
    const branch = (await screen.findByLabelText('Merge branch', { selector: '[data-field="branch"] input' })) as HTMLInputElement;
    fireEvent.change(branch, { target: { value: 'typed-on-alpha' } });
    fireEvent.change(screen.getByLabelText('Check command', { selector: '[data-field="verify"] input' }), { target: { value: 'make alpha' } });
    await goToGamma(container);
    expect((screen.getByLabelText('Merge branch', { selector: '[data-field="branch"] input' }) as HTMLInputElement).value).toBe('main');
    expect((screen.getByLabelText('Check command', { selector: '[data-field="verify"] input' }) as HTMLInputElement).value).toBe('');
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    expect(writtenToGamma()).toEqual([]);
  });

  it('c3401_a_refusal_shown_in_the_header_does_not_follow_to_the_next_project', async () => {
    rig.refuse['PATCH /api/projects/alpha'] = [403, 'only the user may do that'];
    const { container } = draw();
    fireEvent.change(await screen.findByLabelText('Status'), { target: { value: 'scoping' } });
    await screen.findByRole('alert');
    await goToGamma(container);
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('c3401_a_draft_of_the_specification_does_not_follow_to_a_project_already_read', async () => {
    vi.spyOn(window, 'confirm').mockReturnValue(true);
    const { container } = draw();
    // Read before, so the editor is never taken off the page between the two projects.
    client.setQueryData(['spec', 'gamma'], { ...spec(0, ''), project: 'gamma' });
    const area = await openEditor('Write the first version');
    fireEvent.change(area, { target: { value: 'meant for alpha' } });
    await goToGamma(container);
    expect(screen.queryByLabelText(/^Specification \(Markdown\)/)).toBeNull();
    expect(screen.queryByRole('button', { name: /^Save as version/ })).toBeNull();
    expect(writtenToGamma()).toEqual([]);
  });

  it('c3401_an_opened_version_of_the_history_does_not_follow_to_a_project_already_read', async () => {
    rig.versions = [spec(1, 'alpha text')];
    rig.project = project({ spec_version: 1 });
    const { container } = draw();
    client.setQueryData(['spec', 'gamma'], { ...spec(1, 'gamma text'), project: 'gamma' });
    client.setQueryData(['spec', 'gamma', 'versions'], [{ version: 1, note: '', author: 'user', created_at: NOW }]);
    fireEvent.click(await screen.findByRole('button', { name: 'Version 1' }));
    await goToGamma(container);
    expect(screen.getByRole('button', { name: 'Version 1' }).getAttribute('aria-expanded')).toBe('false');
  });
});

describe('ProjectPage repositories', () => {
  it('t06_the_block_is_drawn_under_the_header_and_before_the_specification', async () => {
    rig.repos = [{ name: 'api', path: '/repos/api', main_branch: 'dev', verify_cmd: null }];
    rig.versions = [spec(1, 'The text')];
    rig.project = project({ spec_version: 1 });
    const { container } = draw({ type: 'lead' });
    await screen.findByText('The text');
    await screen.findByText('api');
    const order = ['project-header', 'repositories'].map((name) =>
      container.querySelector(`[data-component="${name}"]`),
    );
    expect(order.every((node) => node !== null)).toBe(true);
    const heading = screen.getByRole('heading', { name: 'Specification' });
    expect(order[0]!.compareDocumentPosition(order[1]!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(order[1]!.compareDocumentPosition(heading) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('t06_a_project_of_one_repository_draws_nothing_of_it_for_the_lead', async () => {
    const { container } = draw({ type: 'lead' });
    await screen.findByRole('heading', { name: 'Alpha' });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(container.querySelector('[data-component="repositories"]')).toBeNull();
  });

  it('t06_what_was_typed_for_one_projects_repository_does_not_follow_to_the_next', async () => {
    rig.others = [project({ id: 3, slug: 'gamma', name: 'Gamma', used_by: [], merge_mode: 'local' })];
    const { container } = draw();
    const label = 'Path of a repository (absolute path of a folder)';
    const path = (await screen.findByLabelText(label)) as HTMLInputElement;
    fireEvent.change(path, { target: { value: '/repos/meant-for-alpha' } });
    expect(path.value).toBe('/repos/meant-for-alpha');
    fireEvent.click(container.querySelector('[data-used-by] a') as HTMLAnchorElement);
    await screen.findByRole('heading', { level: 2, name: 'Gamma' });
    expect(((await screen.findByLabelText(label)) as HTMLInputElement).value).toBe('');
  });
});
