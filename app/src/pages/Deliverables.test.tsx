import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Deliverable, Project } from '../api/types';
import { setStoredToken } from '../shell/browser';
import { Deliverables } from './Deliverables';

function project(id: number, slug: string): Project {
  return {
    id,
    slug,
    name: slug.toUpperCase(),
    repo: '/tmp/x',
    main_branch: 'main',
    verify_cmd: null,
    created_at: 1_700_000_000_000,
    archived_at: null,
    description: '',
    status: 'active',
    spec_version: 0,
    builds_on: [],
    used_by: [], merge_mode: 'local',
  };
}

/** `where` is `<domain>/<element>`, as the command line takes it; the table keeps the two apart. */
function file(id: number, where: string, over: Partial<Deliverable> = {}): Deliverable {
  const [domain, element] = where.split('/');
  return {
    id,
    project_id: 1,
    card_id: 30 + id,
    delivered_at: 1_700_000_000_000 + id * 1000,
    delivered_by: 'worker-1',
    domain,
    element,
    file: `${domain}-${element}-${id}.md`,
    what: `file ${id}`,
    path: `/home/x/deliverables/${domain}-${element}-${id}.md`,
    download: false,
    replaced_at: null,
    run_id: null,
    ...over,
  };
}

const asked: string[] = [];
let projects: Project[] = [project(1, 'demo')];
let delivered: Deliverable[] = [];

function draw() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter>
        <Deliverables />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe('Deliverables', () => {
  beforeEach(() => {
    setStoredToken('user-token');
    asked.length = 0;
    projects = [project(1, 'demo')];
    delivered = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });
        if (url.pathname === '/api/projects') return json(projects);
        if (url.pathname === '/api/deliverables') {
          asked.push(url.search);
          return json(delivered);
        }
        return json([]);
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t04_two_elements_of_one_domain_are_grouped', async () => {
    delivered = [
      file(1, 'docs/guide'),
      file(2, 'docs/api'),
      file(3, 'docs/guide'),
      file(4, 'art/logo'),
    ];
    const { container } = draw();
    await screen.findByText('file 1');
    expect(container.querySelectorAll('[data-domain]')).toHaveLength(2);
    const docs = container.querySelector('[data-domain="docs"]') as HTMLElement;
    expect(docs.querySelectorAll('[data-element]')).toHaveLength(2);
    // The newest delivery of an element comes first, and each file links to its card.
    const guide = docs.querySelector('[data-element="guide"]') as HTMLElement;
    expect(
      [...guide.querySelectorAll('[data-deliverable]')].map((e) =>
        e.getAttribute('data-deliverable'),
      ),
    ).toEqual(['3', '1']);
    expect(guide.querySelector('a')?.getAttribute('href')).toBe('/board?card=33');
    expect(asked[0]).toBe('?project=demo');
  });

  it('t04_the_switch_asks_for_the_replaced_versions', async () => {
    delivered = [file(1, 'docs/guide', { replaced_at: 1_700_100_000_000 })];
    draw();
    await screen.findByText('file 1');
    expect(screen.queryByText(/replaced on/)).not.toBeNull();
    fireEvent.click(screen.getByRole('checkbox', { name: 'Show replaced versions' }));
    await waitFor(() => expect(asked).toContain('?project=demo&all=1'));
  });

  it('t04_an_empty_project_says_so', async () => {
    draw();
    expect(await screen.findByText('Nothing delivered in this project yet.')).toBeTruthy();
  });

  it('t04_nothing_is_asked_before_a_project_is_known', async () => {
    projects = [];
    draw();
    expect(await screen.findByText(/No project registered/)).toBeTruthy();
    expect(asked).toEqual([]);
  });
});
