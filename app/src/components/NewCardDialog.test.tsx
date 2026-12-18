import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CreateCardBody, Repository } from '../api/types';
import { setLocale } from '../i18n';
import { setStoredToken } from '../shell/browser';
import { NewCardDialog } from './NewCardDialog';

let repos: Repository[];
const api: Repository = { name: 'api', path: '/repos/api', main_branch: 'main', verify_cmd: null };

beforeEach(() => {
  setLocale('en');
  setStoredToken('dialog-token');
  repos = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const path = new URL(String(input)).pathname;
      return new Response(JSON.stringify(path === '/api/projects/alpha/repos' ? repos : []), { status: 200 });
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function draw() {
  const created: CreateCardBody[] = [];
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <NewCardDialog
        open
        projectSlug="alpha"
        projectName="Alpha"
        projectRepo="/repos/alpha-web"
        actor={{ type: 'human' }}
        roles={[]}
        onClose={() => {}}
        onCreate={async (body) => {
          created.push(body);
        }}
      />
    </QueryClientProvider>,
  );
  return created;
}

async function create(title: string) {
  fireEvent.change(screen.getByLabelText('Title'), { target: { value: title } });
  fireEvent.click(screen.getByRole('button', { name: 'Create' }));
  await vi.waitFor(() => expect(screen.getByLabelText('Title')).toBeTruthy());
}

describe('NewCardDialog repository', () => {
  it('t04_with_no_repository_more_there_is_no_select', async () => {
    draw();
    // Let the read of the repositories answer before asserting an absence.
    await vi.waitFor(() => expect(vi.mocked(fetch)).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(screen.queryByLabelText('Repository')).toBeNull();
  });

  it('t04_with_one_the_select_lists_the_projects_own_by_its_folder_and_the_other', async () => {
    repos = [api];
    const created = draw();
    const select = (await screen.findByLabelText('Repository')) as HTMLSelectElement;
    expect([...select.options].map((o) => [o.value, o.textContent])).toEqual([
      ['', 'alpha-web'],
      ['api', 'api'],
    ]);
    fireEvent.change(select, { target: { value: 'api' } });
    await create('Split the api');
    await vi.waitFor(() => expect(created).toHaveLength(1));
    expect(created[0].repo).toBe('api');
  });

  it('t04_choosing_the_projects_own_sends_none', async () => {
    repos = [api];
    const created = draw();
    await screen.findByLabelText('Repository');
    await create('Keep it at home');
    await vi.waitFor(() => expect(created).toHaveLength(1));
    expect(created[0].repo).toBeUndefined();
  });
});
