import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Actor, Card, Project } from '../api/types';
import { setLocale } from '../i18n';
import { setStoredToken } from '../shell/browser';
import { Projects } from './Projects';

function project(id: number, name: string, over: Partial<Project> = {}): Project {
  return {
    id,
    slug: name.toLowerCase(),
    name,
    repo: `/repos/${name.toLowerCase()}`,
    main_branch: 'main',
    verify_cmd: null,
    created_at: 1_700_000_000_000,
    archived_at: null,
    description: '',
    status: 'active',
    spec_version: 0,
    builds_on: [],
    used_by: [], merge_mode: 'local',
    ...over,
  };
}

function card(id: number, projectId: number, status: Card['status'], over: Partial<Card> = {}): Card {
  return {
    id,
    project_id: projectId,
    parent_id: null,
    title: `Card ${id}`,
    description: '',
    status,
    position: 1024 + id,
    priority: 'medium',
    assignee: null,
    reviewer: null,
    review_state: null,
    reviewed_by: null,
    reviewed_harness: null,
    approved_sha: null,
    validated_by: null,
    validated_at: null,
    validated_sha: null,
    delegated: false,
    returned_cause: null,
    frozen: null,
    proposal: null,
    entry_seq: 1,
    entered_at: 1_700_000_000_000,
    rework_rounds: 0,
    merged_sha: null,
    merged_at: null,
    created_by: 'lead',
    created_at: 1_700_000_000_000,
    updated_at: 1_700_000_000_000,
    archived_at: null,
    ...over,
  };
}

const posted: unknown[] = [];
let refusal: string | null = null;

function draw(actor: Actor) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={['/projects']}>
        <Routes>
          <Route path="/projects" element={<Projects actor={actor} />} />
          <Route path="/projects/:slug" element={<main data-testid="opened" />} />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe('Projects', () => {
  beforeEach(() => {
    setLocale('en');
    setStoredToken('user-token');
    posted.length = 0;
    refusal = null;
    const projects = [
      project(1, 'Alpha', { description: 'The first app', builds_on: ['beta'] }),
      project(2, 'Beta', { status: 'scoping' }),
      project(3, 'Old', { archived_at: 1_700_000_100_000, status: 'done' }),
    ];
    const cards = [
      card(1, 1, 'todo'),
      card(2, 1, 'todo'),
      card(3, 1, 'review'),
      card(4, 2, 'backlog'),
      card(5, 1, 'done', { archived_at: 1_700_000_050_000 }),
      card(6, 3, 'done'),
    ];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = new URL(String(input));
        const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
        if (url.pathname === '/api/projects' && init?.method === 'POST') {
          posted.push(JSON.parse(String(init.body)));
          if (refusal) return json({ error: { code: 'conflict', message: refusal } }, 409);
          return json(project(9, 'Gamma'));
        }
        if (url.pathname === '/api/projects') return json(projects);
        if (url.pathname === '/api/cards') return json(cards);
        return json([]);
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t02_a_tile_a_project_with_its_status_its_description_and_its_counts', async () => {
    const { container } = draw({ type: 'human' });
    await screen.findByText('The first app');
    const alpha = container.querySelector('[data-project="alpha"]') as HTMLElement;
    expect(alpha.querySelector('a')?.getAttribute('href')).toBe('/projects/alpha');
    expect(alpha.querySelector('[data-badge="status"]')?.textContent).toBe('Active');
    expect(alpha.textContent).toContain('Builds on beta');
    // The counts are the project's cards by column; an archived card is not counted.
    await waitFor(() =>
      expect(alpha.querySelector('[data-count="todo"] dd')?.textContent).toBe('2'),
    );
    expect(alpha.querySelector('[data-count="review"] dd')?.textContent).toBe('1');
    expect(alpha.querySelector('[data-count="done"] dd')?.textContent).toBe('0');
    expect(alpha.querySelector('[data-count="backlog"] dd')?.textContent).toBe('0');
    const beta = container.querySelector('[data-project="beta"]') as HTMLElement;
    expect(beta.querySelector('[data-badge="status"]')?.textContent).toBe('Scoping');
    expect(beta.querySelector('[data-count="backlog"] dd')?.textContent).toBe('1');
  });

  it('t02_the_archived_ones_are_apart_and_folded', async () => {
    const { container } = draw({ type: 'human' });
    await screen.findByText('The first app');
    const live = container.querySelector('[data-list="projects"]') as HTMLElement;
    expect(live.querySelector('[data-project="old"]')).toBeNull();
    const folded = container.querySelector('details[data-list="archived"]') as HTMLDetailsElement;
    expect(folded.open).toBe(false);
    expect(folded.querySelector('summary')?.textContent).toBe('Archived (1)');
    expect(folded.querySelector('[data-project="old"]')).not.toBeNull();
    // An archived project has no counts: its cards are not on the board.
    expect(folded.querySelector('[data-counts]')).toBeNull();
  });

  it('t02_the_form_is_drawn_for_the_user_and_not_for_the_lead', async () => {
    const user = draw({ type: 'human' });
    await screen.findByText('The first app');
    expect(user.container.querySelector('form[data-form="create-project"]')).not.toBeNull();
    cleanup();
    const lead = draw({ type: 'lead' });
    await screen.findByText('The first app');
    expect(lead.container.querySelector('form[data-form="create-project"]')).toBeNull();
  });

  it('t02_the_form_sends_a_slug_a_name_and_a_path_and_opens_the_new_page', async () => {
    draw({ type: 'human' });
    await screen.findByText('The first app');
    const submit = screen.getByRole('button', { name: 'Create the project' }) as HTMLButtonElement;
    expect(submit.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'My New App!' } });
    fireEvent.change(screen.getByLabelText(/^Repository/), { target: { value: ' /work/new ' } });
    fireEvent.click(submit);
    await screen.findByTestId('opened');
    expect(posted).toEqual([{ slug: 'my-new-app', name: 'My New App!', repo: '/work/new' }]);
  });

  it('a_taken_short_name_said_in_french_is_shown_under_the_name', async () => {
    refusal = 'un projet a déjà le nom court `gamma` : choisissez un autre nom';
    draw({ type: 'human' });
    await screen.findByText('The first app');
    fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'Gamma' } });
    fireEvent.change(screen.getByLabelText(/^Repository/), { target: { value: '/work/new' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create the project' }));
    const alert = await screen.findByRole('alert');
    // Before the repository's field, not after it.
    const repo = screen.getByLabelText(/^Repository/);
    expect(alert.compareDocumentPosition(repo) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('t02_a_refused_path_is_shown_under_its_field_with_the_project_it_names', async () => {
    refusal = '`/work/new` is already the repository of project `alpha`: a repository is one project\'s';
    draw({ type: 'human' });
    await screen.findByText('The first app');
    fireEvent.change(screen.getByLabelText('Name'), { target: { value: 'Gamma' } });
    fireEvent.change(screen.getByLabelText(/^Repository/), { target: { value: '/work/new' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create the project' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('project `alpha`');
    // The form stays, with what was typed.
    expect((screen.getByLabelText(/^Repository/) as HTMLInputElement).value).toBe('/work/new');
    expect(screen.queryByTestId('opened')).toBeNull();
  });
});
