import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, useLocation } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Card, Project } from '../api/types';
import { setStoredToken } from '../shell/browser';
import { Mine } from './Mine';

function project(id: number, name: string): Project {
  return {
    id,
    slug: name.toLowerCase(),
    name,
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

function card(id: number, projectId: number, title: string, over: Partial<Card> = {}): Card {
  return {
    id,
    project_id: projectId,
    parent_id: null,
    title,
    description: '',
    status: 'todo',
    position: 1024 + id,
    priority: 'medium',
    assignee: 'user',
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

const requested: string[] = [];

function Where() {
  const location = useLocation();
  return <span data-testid="where">{`${location.pathname}${location.search}`}</span>;
}

function draw() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={['/mine']}>
        <Mine actor={{ type: 'human' }} />
        <Where />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

describe('Mine', () => {
  beforeEach(() => {
    setStoredToken('user-token');
    requested.length = 0;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = new URL(String(input));
        requested.push(`${url.pathname}${url.search}`);
        const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });
        if (url.pathname === '/api/projects')
          return json([project(1, 'Alpha'), project(2, 'Beta')]);
        if (url.pathname === '/api/cards') {
          // Only the holder's cards are asked for; another project's card is not among them.
          return json(
            url.searchParams.get('holder') === 'user'
              ? [
                  card(1, 1, 'Review the alpha plan'),
                  card(2, 2, 'Log the beta harness in', { gesture_for: 40 }),
                ]
              : [card(3, 1, 'Not mine', { assignee: 'worker' })],
          );
        }
        if (url.pathname === '/api/dispatcher')
          return json({
            paused: false,
            max_runs: 3,
            running: 0,
            harnesses: [],
            sandbox: { backend: 'bubblewrap', ok: true, detail: '' },
            lead: { present: false, armed: false, pending: 0 },
          });
        return json([]);
      }),
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('t01_mine_shows_the_cards_of_two_projects_and_not_another', async () => {
    const { container } = draw();
    await screen.findByText('Review the alpha plan');
    await screen.findByText('Log the beta harness in');
    expect(screen.queryByText('Not mine')).toBeNull();
    expect(requested).toContain('/api/cards?holder=user');
    // No project picker, and the five columns are the board's.
    expect(screen.queryByLabelText('Project')).toBeNull();
    expect(container.querySelectorAll('[data-column]')).toHaveLength(5);
    expect(container.querySelectorAll('[data-column="todo"] [data-card-id]')).toHaveLength(2);
    // A tile names its project when it is not the first one's.
    const first = container.querySelector('[data-card-id="1"]') as HTMLElement;
    const second = container.querySelector('[data-card-id="2"]') as HTMLElement;
    expect(first.querySelector('[data-badge="project"]')).toBeNull();
    expect(second.querySelector('[data-badge="project"]')?.textContent).toBe('Beta');
  });

  it('t01_a_gestures_tile_has_its_badge_and_its_origin', async () => {
    const { container } = draw();
    await screen.findByText('Log the beta harness in');
    const gesture = container.querySelector('[data-card-id="2"]') as HTMLElement;
    expect(gesture.querySelector('[data-badge="gesture"]')?.textContent).toBe('Gesture');
    const origin = gesture.querySelector('[data-gesture-origin="40"]') as HTMLElement;
    expect(origin.textContent).toBe('Asked from card #40');
    expect(container.querySelector('[data-card-id="1"] [data-badge="gesture"]')).toBeNull();
    fireEvent.click(origin);
    await waitFor(() => expect(screen.getByTestId('where').textContent).toBe('/mine?card=40'));
  });
});
