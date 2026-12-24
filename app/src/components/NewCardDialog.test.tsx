import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CreateCardBody, Repository } from '../api/types';
import { setLocale } from '../i18n';
import { setStoredToken } from '../shell/browser';
import { NewCardDialog } from './NewCardDialog';

let repos: Repository[];
const api: Repository = { name: 'api', path: '/repos/api', main_branch: 'main', verify_cmd: null };
const web: Repository = { name: 'web', path: '/repos/web', main_branch: 'main', verify_cmd: null };

beforeEach(() => {
  setLocale('en');
  setStoredToken('dialog-token');
  repos = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const path = new URL(String(input)).pathname;
      const listed = path === '/api/projects/alpha/repos' ? repos : path === '/api/projects/beta/repos' ? [web] : [];
      return new Response(JSON.stringify(listed), { status: 200 });
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const role = (name: string, duty: 'work' | 'review') =>
  ({ name, duty, active: true, harness: 'fake', prompt: '', skills: [], max_instances: 2, network: 'host', sandbox: 'enforced', builtin: false }) as never;

function draw(withRoles: never[] = []) {
  const created: CreateCardBody[] = [];
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  // As the board holds it: one dialog that stays mounted, `open` and the project changing under it.
  const dialog = (open: boolean, slug: string) => (
    <QueryClientProvider client={qc}>
      <NewCardDialog
        open={open}
        projectSlug={slug}
        projectName={slug}
        projectRepo={`/repos/${slug}-web`}
        actor={{ type: 'human' }}
        roles={withRoles}
        onClose={() => {}}
        onCreate={async (body) => {
          created.push(body);
        }}
      />
    </QueryClientProvider>
  );
  const { rerender } = render(dialog(true, 'alpha'));
  const reopen = (slug: string) => {
    rerender(dialog(false, ''));
    rerender(dialog(true, slug));
  };
  return Object.assign(created, { reopen });
}

async function create(title: string) {
  fireEvent.change(screen.getByLabelText('Title'), { target: { value: title } });
  fireEvent.click(screen.getByRole('button', { name: 'Create and launch' }));
  await vi.waitFor(() => expect(screen.getByLabelText('Title')).toBeTruthy());
}

describe('NewCardDialog roles', () => {
  it('t05_proposes_the_usual_roles_and_launches_the_card_it_made', async () => {
    const created = draw([role('worker', 'work'), role('qc', 'review')] as never[]);
    await vi.waitFor(() => expect(screen.getByLabelText('Assignee')).toBeTruthy());
    expect((screen.getByLabelText('Assignee') as HTMLSelectElement).value).toBe('worker');
    expect((screen.getByLabelText('Reviewer') as HTMLSelectElement).value).toBe('qc');

    fireEvent.change(screen.getByLabelText('Title'), { target: { value: 'Fix the rounding' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create and launch' }));
    await vi.waitFor(() => expect(created).toHaveLength(1));
    expect(created[0]).toMatchObject({ status: 'todo', assignee: 'worker', reviewer: 'qc' });
  });

  it('t05_the_worker_is_proposed_over_another_work_role_listed_first', async () => {
    draw([role('researcher', 'work'), role('worker', 'work')] as never[]);
    await vi.waitFor(() => expect(screen.getByLabelText('Assignee')).toBeTruthy());
    expect((screen.getByLabelText('Assignee') as HTMLSelectElement).value).toBe('worker');
  });

  it('t05_keeps_the_card_for_later_in_the_backlog', async () => {
    const created = draw([role('worker', 'work')] as never[]);
    await vi.waitFor(() => expect(screen.getByLabelText('Assignee')).toBeTruthy());
    fireEvent.change(screen.getByLabelText('Title'), { target: { value: 'One day' } });
    fireEvent.click(screen.getByRole('button', { name: 'Keep for later' }));
    await vi.waitFor(() => expect(created).toHaveLength(1));
    expect(created[0]).toMatchObject({ status: 'backlog', assignee: 'worker' });
  });

  it('t05_with_no_role_the_card_leaves_with_no_assignee', async () => {
    const created = draw();
    fireEvent.change(screen.getByLabelText('Title'), { target: { value: 'Bare' } });
    fireEvent.click(screen.getByRole('button', { name: 'Create and launch' }));
    await vi.waitFor(() => expect(created).toHaveLength(1));
    expect(created[0].assignee).toBeUndefined();
  });

  it('t05_has_no_column_of_its_own_the_two_buttons_are_the_choice', async () => {
    draw();
    await vi.waitFor(() => expect(screen.getByLabelText('Priority')).toBeTruthy());
    expect(screen.queryByLabelText('Column')).toBeNull();
    expect(screen.getByRole('button', { name: 'Create and launch' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Keep for later' })).toBeTruthy();
  });
});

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

  it.each(['alpha', 'beta'])('t04_a_choice_left_behind_is_gone_when_the_dialog_reopens_on_%s', async (slug) => {
    repos = [api];
    const created = draw();
    fireEvent.change(await screen.findByLabelText('Repository'), { target: { value: 'api' } });
    created.reopen(slug);
    const select = (await screen.findByLabelText('Repository')) as HTMLSelectElement;
    expect(select.value).toBe('');
    await create('Start over');
    await vi.waitFor(() => expect(created).toHaveLength(1));
    expect(created[0].repo).toBeUndefined();
  });
});

describe('NewCardDialog keyboard', () => {
  it('t05_the_focus_lands_in_the_title_escape_closes_and_the_focus_comes_back', () => {
    const onClose = vi.fn();
    const opener = document.createElement('button');
    opener.textContent = 'New card';
    document.body.append(opener);
    opener.focus();
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const view = render(
      <QueryClientProvider client={qc}>
        <NewCardDialog
          open
          projectSlug="alpha"
          actor={{ type: 'human' }}
          roles={[]}
          onClose={onClose}
          onCreate={async () => {}}
        />
      </QueryClientProvider>,
    );

    const title = screen.getByLabelText('Title');
    expect(document.activeElement).toBe(title);
    fireEvent.keyDown(title, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(1);
    view.unmount();
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });

  it('t05_tab_stays_inside_the_dialog_and_wraps_around', () => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={qc}>
        <NewCardDialog
          open
          projectSlug="alpha"
          actor={{ type: 'human' }}
          roles={[]}
          onClose={() => {}}
          onCreate={async () => {}}
        />
      </QueryClientProvider>,
    );
    const first = screen.getByRole('button', { name: 'Close' });
    const last = screen.getByRole('button', { name: 'Create and launch' });
    last.focus();
    fireEvent.keyDown(last, { key: 'Tab' });
    expect(document.activeElement).toBe(first);
    first.focus();
    fireEvent.keyDown(first, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(last);
  });
});
