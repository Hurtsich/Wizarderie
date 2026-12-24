import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ConfigView, HarnessSheet } from '../../api/types';
import { setLocale } from '../../i18n';
import { Harnesses } from './Harnesses';

// The noon of `test-clock.ts`, in milliseconds as every instant the API gives.
const NOW = new Date(2026, 5, 21, 12, 0).getTime();

const SHEETS: HarnessSheet[] = [
  {
    id: 'claude-code',
    available: true,
    detail: 'ready',
    version: '1.2.3',
    needs_network: true,
    steer: 'stdin',
    resume: true,
    usage: true,
    login: 'wzdr harness login claude-code',
    roles: ['worker', 'reviewer'],
    suspension: null,
    windows: [
      {
        harness: 'claude-code',
        name: 'five_hour',
        label: '5-hour',
        used: 0.25,
        status: 'allowed',
        reset_at: NOW + 1_800_000,
        read_at: NOW - 60_000,
        source: 'status',
      },
    ],
  },
  {
    id: 'fake',
    available: true,
    detail: 'fake harness',
    version: '0.1.0',
    needs_network: false,
    steer: 'inbox_file',
    resume: false,
    usage: false,
    login: null,
    roles: ['tester'],
    suspension: {
      cause: 'harness_limit',
      losses: 1,
      since: NOW - 600_000,
      next_trial_at: NOW + 1_200_000,
    },
    windows: [],
  },
];

const CONFIG_VIEW: ConfigView = {
  changed: false,
  error: null,
  path: '/tmp/home/config.toml',
  config: {
    config_version: 1,
    lead: { harness: 'claude-code' },
  },
};

let resumeCalls: string[];

beforeEach(() => {
  setLocale('en');
  resumeCalls = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const rawUrl = typeof input === 'string' ? input : input.toString();
      const url = new URL(rawUrl, 'http://localhost').pathname;
      const method = init?.method ?? 'GET';
      if (method === 'GET' && url === '/api/ops/harnesses') {
        return new Response(JSON.stringify(SHEETS), { status: 200 });
      }
      if (method === 'GET' && url === '/api/config') {
        return new Response(JSON.stringify(CONFIG_VIEW), { status: 200 });
      }
      if (method === 'POST' && url === '/api/harnesses/fake/resume') {
        resumeCalls.push('fake');
        return new Response(JSON.stringify({ ok: true }), { status: 200 });
      }
      return new Response('{}', { status: 404 });
    }),
  );
  Object.assign(navigator, {
    clipboard: { writeText: vi.fn(async () => {}) },
  });
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderHarnesses(canEdit: boolean) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <Harnesses canEdit={canEdit} />
    </QueryClientProvider>,
  );
}

describe('Harnesses settings', () => {
  it('t03_shows_sheet_capabilities_login_copy_roles_lead_mark_and_suspension_resume', async () => {
    renderHarnesses(true);

    expect(await screen.findByText('claude-code')).toBeTruthy();
    expect(screen.getByText('1.2.3')).toBeTruthy();
    expect(screen.getByText('Available')).toBeTruthy();
    expect(screen.getByText('Standard input')).toBeTruthy();
    expect(screen.getByText('Inbox file')).toBeTruthy();
    expect(screen.getByText('Required')).toBeTruthy();
    expect(screen.getByText('Not required')).toBeTruthy();
    expect(screen.getByText('worker')).toBeTruthy();
    expect(screen.getByText('reviewer')).toBeTruthy();
    expect(screen.getByText('Lead')).toBeTruthy();

    const loginCode = screen.getByText('wzdr harness login claude-code');
    expect(loginCode).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Copy' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Copied' })).toBeTruthy());

    expect(screen.getByText('Suspended')).toBeTruthy();
    // Instants read as seconds give another century and thousands of days.
    expect(screen.getByText(/Suspended since 6\/21\/26, 11:50/)).toBeTruthy();
    expect(screen.getByText('Next trial in 20 min')).toBeTruthy();
    expect(screen.getByText('resets in 30 min')).toBeTruthy();
    expect(screen.getByText('read 1 min ago')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Lift suspension' }));
    await waitFor(() => expect(resumeCalls).toEqual(['fake']));

    cleanup();
    renderHarnesses(false);
    expect(await screen.findByText('Suspended')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Lift suspension' })).toBeNull();
  });

  it('updates_countdown_as_time_advances', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    vi.setSystemTime(NOW);
    try {
      renderHarnesses(true);
      expect(await screen.findByText('Next trial in 20 min')).toBeTruthy();

      await act(async () => {
        await vi.advanceTimersByTimeAsync(60_000);
      });
      expect(screen.getByText('Next trial in 19 min')).toBeTruthy();
    } finally {
      vi.useRealTimers();
    }
  });
});
