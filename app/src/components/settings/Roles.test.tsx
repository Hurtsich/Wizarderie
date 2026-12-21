import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { HarnessSheet, Role, SaveRoleBody } from '../../api/types';
import { setLocale } from '../../i18n';
import { Roles } from './Roles';

const SHEETS: HarnessSheet[] = [
  {
    id: 'claude-code',
    available: true,
    detail: 'ready',
    needs_network: true,
    steer: 'stdin',
    resume: true,
    usage: true,
    roles: ['worker'],
    windows: [],
  },
  {
    id: 'fake',
    available: true,
    detail: 'ready',
    needs_network: false,
    steer: 'stdin',
    resume: true,
    usage: true,
    roles: [],
    windows: [],
  },
];

let rolesData: Role[];
let savedCalls: Array<{ name: string; body: SaveRoleBody }>;

beforeEach(() => {
  setLocale('en');
  savedCalls = [];
  rolesData = [
    {
      name: 'worker',
      duty: 'work',
      harness: 'claude-code',
      model: 'sonnet',
      effort: null,
      prompt: 'Work carefully.',
      skills: ['rust'],
      max_instances: 2,
      network: 'host',
      sandbox: 'enforced',
      active: true,
      builtin: true,
    },
    {
      name: 'custom-dormant',
      duty: 'review',
      harness: 'fake',
      model: null,
      effort: null,
      prompt: '',
      skills: [],
      max_instances: 1,
      network: 'none',
      sandbox: 'off',
      active: false,
      builtin: false,
    },
  ];

  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const rawUrl = typeof input === 'string' ? input : input.toString();
      const url = new URL(rawUrl, 'http://localhost').pathname;
      const method = init?.method ?? 'GET';
      if (method === 'GET' && url === '/api/roles') {
        return new Response(JSON.stringify(rolesData), { status: 200 });
      }
      if (method === 'GET' && url === '/api/ops/harnesses') {
        return new Response(JSON.stringify(SHEETS), { status: 200 });
      }
      if (method === 'PUT' && url.startsWith('/api/roles/')) {
        const name = decodeURIComponent(url.slice('/api/roles/'.length));
        const body = JSON.parse(String(init?.body ?? '{}')) as SaveRoleBody;
        savedCalls.push({ name, body });
        if (body.network === 'none' && body.harness === 'claude-code') {
          return new Response(
            JSON.stringify({
              error: {
                code: 'invalid',
                message: 'the harness `claude-code` needs the network: set the role’s network to `host`',
              },
            }),
            { status: 400 },
          );
        }
        const next: Role = {
          name,
          duty: body.duty,
          harness: body.harness,
          model: body.model ?? null,
          effort: body.effort ?? null,
          prompt: body.prompt ?? '',
          skills: body.skills ?? [],
          max_instances: body.max_instances,
          network: body.network,
          sandbox: body.sandbox,
          active: body.active,
          builtin: body.builtin ?? false,
        };
        rolesData = rolesData.some((r) => r.name === name)
          ? rolesData.map((r) => (r.name === name ? next : r))
          : [...rolesData, next];
        return new Response(JSON.stringify(next), { status: 200 });
      }
      return new Response('{}', { status: 404 });
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderRoles(canEdit: boolean) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <Roles canEdit={canEdit} />
    </QueryClientProvider>,
  );
}

describe('Roles settings', () => {
  it('t05_edits_role_whole_shows_network_refusal_and_requires_name_on_new_role', async () => {
    renderRoles(true);

    const inactiveRow = (await screen.findByText('custom-dormant')).closest('li')!;
    expect(within(inactiveRow).getByText('Inactive')).toBeTruthy();

    const workerRow = screen.getByText('worker').closest('li')!;
    expect(within(workerRow).getByText('Built-in')).toBeTruthy();
    fireEvent.click(within(workerRow).getByRole('button', { name: 'Edit' }));

    // Built-in role's name and duty are not form fields.
    expect(screen.queryByLabelText('Name')).toBeNull();
    expect(screen.queryByLabelText('Duty')).toBeNull();

    // Refusal when network is set to none on claude-code.
    fireEvent.change(screen.getByLabelText('Network'), { target: { value: 'none' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save role' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('needs the network');
    // Error is shown in the network field container.
    expect(screen.getByLabelText('Network').parentElement?.textContent).toContain('needs the network');

    // Fix network back to host, edit harness, model, and cap, then save whole.
    fireEvent.change(screen.getByLabelText('Network'), { target: { value: 'host' } });
    fireEvent.change(screen.getByLabelText('Harness'), { target: { value: 'fake' } });
    fireEvent.change(screen.getByLabelText('Model'), { target: { value: 'haiku' } });
    fireEvent.change(screen.getByLabelText('Max instances'), { target: { value: '3' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save role' }));

    await waitFor(() => expect(savedCalls).toHaveLength(2));
    expect(savedCalls[1]).toEqual({
      name: 'worker',
      body: {
        active: true,
        builtin: true,
        duty: 'work',
        effort: null,
        harness: 'fake',
        max_instances: 3,
        model: 'haiku',
        name: 'worker',
        network: 'host',
        prompt: 'Work carefully.',
        sandbox: 'enforced',
        skills: ['rust'],
      },
    });

    // New role requires a name.
    fireEvent.click(screen.getByRole('button', { name: 'New role' }));
    fireEvent.click(screen.getByRole('button', { name: 'Save role' }));
    expect(await screen.findByText('A role name is required.')).toBeTruthy();
    expect(savedCalls).toHaveLength(2);
  });
});
