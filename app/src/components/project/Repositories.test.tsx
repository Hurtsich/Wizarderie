import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Actor, Project, Repository } from '../../api/types';
import { setLocale } from '../../i18n';
import { setStoredToken } from '../../shell/browser';
import { Repositories } from './Repositories';

const project: Project = {
  id: 1,
  slug: 'alpha',
  name: 'Alpha',
  repo: '/repos/alpha-web',
  main_branch: 'main',
  verify_cmd: 'make check',
  created_at: 1_700_000_000_000,
  archived_at: null,
  description: '',
  status: 'active',
  spec_version: 0,
  builds_on: [],
  used_by: [], merge_mode: 'local',
};

let repos: Repository[];
let actor: Actor;
let refuse: Record<string, [number, string]>;
let sent: Array<{ method: string; path: string; body: unknown }>;

beforeEach(() => {
  setLocale('en');
  setStoredToken('repos-token');
  actor = { type: 'human' };
  refuse = {};
  sent = [];
  repos = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const path = new URL(String(input)).pathname;
      const method = init?.method ?? 'GET';
      const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
      if (path === '/api/whoami') return json(actor);
      if (method !== 'GET') sent.push({ method, path, body: init?.body ? JSON.parse(String(init.body)) : undefined });
      const refused = refuse[`${method} ${path}`];
      if (refused) return json({ error: { code: 'refused', message: refused[1] } }, refused[0]);
      if (path === '/api/projects/alpha/repos') return json(repos);
      return json([]);
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function draw() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <Repositories project={project} />
    </QueryClientProvider>,
  );
}

describe('Repositories', () => {
  it('t02_a_project_with_none_shows_its_own_alone_and_the_user_the_form', async () => {
    const { container } = draw();
    await screen.findByLabelText('Path of a repository (absolute path of a folder)');
    const rows = [...container.querySelectorAll('[data-repo]')];
    expect(rows.map((r) => r.getAttribute('data-repo'))).toEqual(['alpha-web']);
    expect(rows[0].textContent).toContain('/repos/alpha-web');
    expect(screen.queryByRole('button', { name: /^Remove/ })).toBeNull();
  });

  it('t02_with_none_the_lead_and_an_agent_see_nothing_of_it', async () => {
    actor = { type: 'lead' };
    const { container } = draw();
    await waitFor(() => expect(vi.mocked(fetch).mock.calls.length).toBeGreaterThanOrEqual(2));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(container.innerHTML).toBe('');
  });

  it('t02_with_two_its_own_comes_first_then_the_two_by_name_with_branch_and_command', async () => {
    repos = [
      { name: 'api', path: '/repos/api', main_branch: 'dev', verify_cmd: 'cargo test' },
      { name: 'docs', path: '/repos/docs', main_branch: 'main', verify_cmd: null },
    ];
    const { container } = draw();
    await screen.findByText('api');
    const rows = [...container.querySelectorAll('[data-repo]')];
    expect(rows.map((r) => r.getAttribute('data-repo'))).toEqual(['alpha-web', 'api', 'docs']);
    const api = within(rows[1] as HTMLElement);
    expect((api.getByLabelText('Merge branch') as HTMLInputElement).value).toBe('dev');
    expect((api.getByLabelText('Verification command') as HTMLInputElement).value).toBe('cargo test');
    expect(rows[1].textContent).toContain('/repos/api');
  });

  it('t02_the_lead_sees_them_without_a_form_and_without_remove', async () => {
    actor = { type: 'lead' };
    repos = [{ name: 'api', path: '/repos/api', main_branch: 'dev', verify_cmd: null }];
    const { container } = draw();
    await screen.findByText('api');
    expect(container.querySelector('[data-repo-form]')).toBeNull();
    expect(screen.queryByRole('button', { name: /^Remove/ })).toBeNull();
    expect(container.querySelector('input')).toBeNull();
  });

  it('t02_a_conflict_of_the_server_is_shown_under_the_paths_field', async () => {
    refuse['POST /api/projects/alpha/repos'] = [409, 'path already holds a repository of this project'];
    const { container } = draw();
    const path = await screen.findByLabelText('Path of a repository (absolute path of a folder)');
    fireEvent.change(path, { target: { value: '/repos/alpha-web' } });
    fireEvent.click(screen.getByRole('button', { name: 'Add the repository' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toBe('path already holds a repository of this project');
    expect(alert.getAttribute('data-field-error')).toBe('repo-path');
    expect(container.querySelector('[data-repo-form]')?.contains(alert)).toBe(true);
    expect(sent[0].body).toEqual({ path: '/repos/alpha-web' });
  });

  it('t02_remove_sends_the_removal_and_its_conflict_shows_the_count', async () => {
    repos = [{ name: 'api', path: '/repos/api', main_branch: 'dev', verify_cmd: null }];
    refuse['DELETE /api/projects/alpha/repos/api'] = [409, 'repository `api` is the repository of 3 card(s)'];
    draw();
    fireEvent.click(await screen.findByRole('button', { name: 'Remove the repository api' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('3 card(s)');
    expect(sent).toEqual([{ method: 'DELETE', path: '/api/projects/alpha/repos/api', body: undefined }]);
  });

  it('t02_a_changed_branch_is_sent_as_a_patch', async () => {
    repos = [{ name: 'api', path: '/repos/api', main_branch: 'dev', verify_cmd: null }];
    draw();
    const branch = await screen.findByLabelText('Merge branch', { selector: '[data-repo="api"] input' });
    fireEvent.change(branch, { target: { value: 'trunk' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() =>
      expect(sent).toEqual([
        { method: 'PATCH', path: '/api/projects/alpha/repos/api', body: { main_branch: 'trunk' } },
      ]),
    );
  });
});
