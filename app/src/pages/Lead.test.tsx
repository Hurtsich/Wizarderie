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

  it('t09_tells_how_to_open_the_desktop_app_and_what_a_browser_still_does', async () => {
    // A browser has no lead terminal: the page says how to get one and what it still does.
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify({}), { status: 200 })),
    );
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { container } = render(
      <QueryClientProvider client={qc}>
        <MemoryRouter>
          <Lead />
        </MemoryRouter>
      </QueryClientProvider>,
    );

    // How to open the desktop application: the command the guide says, shown as a command.
    expect(await screen.findByText('wzdr open')).toBeTruthy();
    expect(container.textContent).toContain('run this in the project');
    // What the browser still does: everything except the lead's terminal.
    expect(container.textContent).toContain('Everything else works here');
    expect(screen.getByRole('link', { name: 'Back to board' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Start the lead' })).toBeNull();
  });
});
