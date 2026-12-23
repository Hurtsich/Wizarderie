import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Actor, Project } from '../../api/types';
import { setStoredToken } from '../../shell/browser';
import { ProjectHeader } from './ProjectHeader';

const project: Project = {
  id: 1,
  slug: 'repo',
  name: 'repo',
  description: '',
  status: 'active',
  repo: '/r',
  main_branch: 'main',
  verify_cmd: null,
  merge_mode: 'local',
  builds_on: [],
  used_by: [],
  spec_version: 0,
  created_at: 1_700_000_000_000,
  archived_at: null,
};

function show(actor: Actor, shown: Project = project) {
  const client = new QueryClient({ defaultOptions: { mutations: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <ProjectHeader project={shown} actor={actor} projects={[shown]} />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

const choice = () => screen.queryByRole('combobox', { name: 'Merges' }) as HTMLSelectElement | null;

beforeEach(() => setStoredToken('test-token'));
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('ProjectHeader, how the cards are merged', () => {
  it('t01_the_choice_shows_the_mode_and_saves_it_and_the_lead_only_reads_it', async () => {
    const sent = vi.fn(async (_url: RequestInfo | URL, init?: RequestInit) => {
      return new Response(JSON.stringify({ ...project, ...JSON.parse(String(init?.body ?? '{}')) }));
    });
    vi.stubGlobal('fetch', sent);
    show({ type: 'human' });
    expect(choice()?.value).toBe('local');
    fireEvent.change(choice()!, { target: { value: 'pull_request' } });
    await waitFor(() => expect(sent).toHaveBeenCalled());
    const [url, init] = sent.mock.calls[0];
    expect(String(url)).toContain('/api/projects/repo');
    expect(JSON.parse(String(init?.body))).toEqual({ merge_mode: 'pull_request' });

    cleanup();
    show({ type: 'lead' }, { ...project, merge_mode: 'pull_request' });
    expect(choice()).toBeNull();
    expect(screen.getByText('by a pull request')).not.toBeNull();

    cleanup();
    show({ type: 'human' }, { ...project, archived_at: 1_700_000_000_000 });
    expect(choice()).toBeNull();
  });

  it('t01_a_refused_switch_is_said_under_the_choice_which_keeps_the_mode', async () => {
    const message = 'project `repo` has 1 card(s) waiting for a pull request: merge or close them first';
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify({ error: { code: 'conflict', message } }), { status: 409 })),
    );
    show({ type: 'human' }, { ...project, merge_mode: 'pull_request' });
    fireEvent.change(choice()!, { target: { value: 'local' } });
    await waitFor(() =>
      expect(document.querySelector('[data-field-error="merges"]')?.textContent).toBe(message),
    );
    expect(choice()?.value).toBe('pull_request');
  });
});
