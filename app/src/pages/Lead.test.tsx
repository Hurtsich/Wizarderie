import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SetupState } from '../api/types';
import { queryKeys } from '../api/hooks';
import type { LeadTerminal } from '../shell';
import { Lead } from './Lead';

const mockState = vi.hoisted(() => ({
  lead: null as LeadTerminal | null,
}));

vi.mock('../shell', () => ({
  getShell: () => ({
    serverInfo: async () => ({ url: 'http://127.0.0.1:1', token: 'user-token' }),
    lead: mockState.lead,
  }),
}));

vi.mock('@xterm/xterm', () => {
  class MockTerminal {
    cols = 80;
    rows = 24;
    loadAddon() {}
    open() {}
    focus() {}
    dispose() {}
    write() {}
    onData() {
      return { dispose: () => {} };
    }
    onResize() {
      return { dispose: () => {} };
    }
  }
  return { Terminal: MockTerminal };
});

vi.mock('@xterm/addon-fit', () => {
  class MockFitAddon {
    activate() {}
    dispose() {}
    fit() {}
    proposeDimensions() {
      return { cols: 80, rows: 24 };
    }
  }
  return { FitAddon: MockFitAddon };
});

const INCOMPLETE: SetupState = {
  complete: false,
  steps: [
    { id: 'sandbox', done: true, detail: 'the self-test passes', commands: [] },
    { id: 'git', done: true, detail: 'git runs', commands: [] },
    { id: 'lead', done: false, detail: 'claude-code is not installed', commands: ['wzdr setup'] },
    { id: 'agents', done: true, detail: 'claude-code', commands: [] },
    { id: 'roles', done: true, detail: 'every active role has its harness', commands: [] },
    { id: 'project', done: true, detail: '1 project(s)', commands: [] },
  ],
};

const COMPLETE: SetupState = {
  complete: true,
  steps: INCOMPLETE.steps.map((s) => ({ ...s, done: true, commands: [] })),
};

describe('Lead', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    mockState.lead = null;
  });

  it('t03_shows_installation_title_and_steps_until_complete_then_starts_lead_once', async () => {
    const start = vi.fn().mockResolvedValue({ resumed: false });
    const stop = vi.fn().mockResolvedValue(undefined);
    mockState.lead = {
      start,
      write: vi.fn().mockResolvedValue(undefined),
      resize: vi.fn().mockResolvedValue(undefined),
      stop,
    };

    let currentState: SetupState = INCOMPLETE;
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = String(input);
        if (url.includes('/api/setup')) {
          return new Response(JSON.stringify(currentState), { status: 200 });
        }
        return new Response(JSON.stringify({}), { status: 200 });
      }),
    );

    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { container } = render(
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <Lead />
        </MemoryRouter>
      </QueryClientProvider>,
    );

    expect(await screen.findByRole('heading', { name: 'Installation' })).toBeTruthy();
    expect(container.querySelector('[data-block="setup-steps"]')).not.toBeNull();
    expect(screen.getByText('wzdr setup')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Start the lead' })).toBeNull();
    await waitFor(() => expect(start).toHaveBeenCalledTimes(1));

    // State turns complete -> title returns to Lead terminal, "Start the lead" appears.
    currentState = COMPLETE;
    await qc.invalidateQueries({ queryKey: queryKeys.setup });

    const startLeadBtn = await screen.findByRole('button', { name: 'Start the lead' });
    expect(screen.getByRole('heading', { name: 'Lead terminal' })).toBeTruthy();
    expect(container.querySelector('[data-block="setup-steps"]')).toBeNull();

    // Clicking "Start the lead" stops the previous session and restarts the terminal once.
    fireEvent.click(startLeadBtn);
    await waitFor(() => expect(start).toHaveBeenCalledTimes(2));
    expect(stop).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('button', { name: 'Start the lead' })).toBeNull();
  });
});

describe('Lead in a plain browser', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    mockState.lead = null;
  });

  // A launch specification with a token, for a page that would read it: this one must not.
  const fetched = vi.fn(async (input: RequestInfo | URL) =>
    String(input).includes('/api/lead/spec')
      ? new Response(
          JSON.stringify({
            program: 'harness-run',
            args: [],
            env: [['WZDR_TOKEN', 'lead-token']],
            cwd: '/repos/demo',
            resumed: false,
            assistant: false,
          }),
          { status: 200 },
        )
      : new Response(JSON.stringify({}), { status: 200 }),
  );

  function renderPage() {
    vi.stubGlobal('fetch', fetched);
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    return render(
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <Lead />
        </MemoryRouter>
      </QueryClientProvider>,
    );
  }

  it('t09_launches_the_desktop_app_runs_the_lead_by_command_and_never_shows_a_token', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    });
    const { container } = renderPage();

    // The desktop application is launched from a clone of the repository; `wzdr open` opens
    // this very page in a browser and must not be offered as the way to the terminal.
    expect(await screen.findByText('cd app && npm run tauri dev')).toBeTruthy();
    expect(container.textContent).toContain('runs from a clone of the repository');
    expect(container.textContent).not.toContain('wzdr open');
    expect(
      screen.getByRole('button', { name: 'Copy command: cd app && npm run tauri dev' }),
    ).toBeTruthy();

    // What the user does here without the lead.
    expect(container.textContent).toContain('validate the approved cards');

    // The lead runs by its own command, with its copy: the page never reads the launch
    // specification, so no token of the lead's ever reaches a browser.
    expect(container.textContent).toContain('Or run the lead in this terminal:');
    expect(screen.getByText('wzdr lead start')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Copy command: wzdr lead start' }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith('wzdr lead start'));

    // A plain browser receives no launch environment: no token on the page, ever.
    expect(container.textContent).not.toContain('WZDR_TOKEN');
    expect(container.textContent).not.toContain('WZDR_URL');
    expect(container.textContent).not.toContain('lead-token');
    expect(fetched.mock.calls.filter(([url]) => String(url).includes('/api/lead/spec'))).toEqual([]);
    expect(screen.getByRole('link', { name: 'Back to board' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Start the lead' })).toBeNull();
  });
});
