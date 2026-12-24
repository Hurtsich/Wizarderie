import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ConfigView } from '../../api/types';
import { setLocale } from '../../i18n';
import { Configuration } from './Configuration';

const CONFIG_VIEW: ConfigView = {
  changed: false,
  error: null,
  path: '/var/lib/wzdr/config.toml',
  config: {
    config_version: 1,
    server: { port: 7717 },
    lead: { harness: 'claude-code' },
    sandbox: {
      mount: [{ path: '/opt/toolchain', access: 'ro' }],
      env: { RUST_LOG: 'info' },
    },
    harness: {
      'claude-code': { program: '/usr/local/bin/claude', auth: 'config_dir' },
    },
  },
};

beforeEach(() => {
  setLocale('en');
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const rawUrl = typeof input === 'string' ? input : input.toString();
      const url = new URL(rawUrl, 'http://localhost').pathname;
      if (url === '/api/config') {
        return new Response(JSON.stringify(CONFIG_VIEW), { status: 200 });
      }
      return new Response('{}', { status: 404 });
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe('Configuration settings', () => {
  it('t06_shows_port_lead_mount_program_path_and_restart_sentence_with_no_inputs', async () => {
    const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { container } = render(
      <QueryClientProvider client={qc}>
        <Configuration />
      </QueryClientProvider>,
    );

    expect(await screen.findByText('/var/lib/wzdr/config.toml')).toBeTruthy();
    expect(screen.getByText(/Edit the file, then run wzdr stop/)).toBeTruthy();
    expect(screen.getByText('7717')).toBeTruthy();
    expect(screen.getAllByText('claude-code').length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText('/opt/toolchain')).toBeTruthy();
    expect(screen.getByText('ro')).toBeTruthy();
    expect(screen.getByText('RUST_LOG=info')).toBeTruthy();
    expect(screen.getByText('/usr/local/bin/claude')).toBeTruthy();
    expect(screen.getByText('config_dir')).toBeTruthy();

    expect(screen.queryByRole('alert')).toBeNull();
    expect(container.querySelectorAll('input, select, textarea, button')).toHaveLength(0);
  });

  it('says the server runs on the older file, and why the new one cannot be read', async () => {
    for (const [error, sentence] of [
      [null, /The file changed since the server started: what is shown/],
      ['bad line 3', /cannot be read: bad line 3/],
    ] as const) {
      vi.stubGlobal(
        'fetch',
        vi.fn(async () =>
          new Response(JSON.stringify({ ...CONFIG_VIEW, changed: true, error }), { status: 200 }),
        ),
      );
      const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      render(
        <QueryClientProvider client={qc}>
          <Configuration />
        </QueryClientProvider>,
      );
      expect((await screen.findByRole('alert')).textContent).toMatch(sentence);
      cleanup();
    }
  });
});
