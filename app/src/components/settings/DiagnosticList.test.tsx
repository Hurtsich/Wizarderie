import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Diagnostic } from '../../api/types';
import { setLocale } from '../../i18n';
import { DiagnosticList } from './DiagnosticList';

beforeEach(() => {
  setLocale('en');
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const TEN_CHECKS: Diagnostic = {
  checks: [
    { id: 'server', state: 'ok', detail: 'version 0.4.0, schema 8, running for 10 s' },
    { id: 'database', state: 'ok', detail: '100 bytes, and 0 bytes in the write-ahead file' },
    { id: 'backup', state: 'warning', detail: 'there is no backup', fix: 'wzdr backup' },
    { id: 'dispatcher', state: 'warning', detail: 'the dispatcher is paused', fix: 'wzdr setting set dispatcher.paused off' },
    { id: 'sandbox', state: 'failing', detail: 'bwrap missing' },
    { id: 'git', state: 'ok', detail: 'git version 2.43.0' },
    { id: 'repo:demo/service', state: 'failing', detail: 'not a git repository' },
    { id: 'harness:claude-code', state: 'ok', detail: 'available' },
    { id: 'skills', state: 'ok', detail: '6 skills installed' },
    { id: 'lead', state: 'ok', detail: 'the lead session is watching' },
  ],
};

function renderDiagnostic(data: Diagnostic) {
  vi.stubGlobal(
    'fetch',
    vi.fn(async () => new Response(JSON.stringify(data), { status: 200 })),
  );
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <DiagnosticList />
    </QueryClientProvider>,
  );
}

describe('DiagnosticList', () => {
  it('t03_lists_ten_checks_counts_two_failing_has_copy_buttons_and_titles_repo', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    });

    const { container } = renderDiagnostic(TEN_CHECKS);

    await waitFor(() => {
      expect(container.querySelectorAll('[data-check-id]')).toHaveLength(10);
    });

    expect(screen.getByTestId('diagnostic-summary').textContent).toContain('2 checks fail');

    const repoItem = container.querySelector('[data-check-id="repo:demo/service"]') as HTMLElement;
    expect(repoItem).not.toBeNull();
    expect(repoItem.textContent).toContain('demo/service');
    expect(repoItem.textContent).toContain('Repository: demo/service');

    // Each fix has its copy button.
    for (const cmd of ['wzdr backup', 'wzdr setting set dispatcher.paused off']) {
      const btn = screen.getByRole('button', { name: `Copy command: ${cmd}` });
      expect(btn).toBeTruthy();
      fireEvent.click(btn);
      await waitFor(() => expect(writeText).toHaveBeenCalledWith(cmd));
    }

    // Check states show both mark and word.
    const sandboxItem = container.querySelector('[data-check-id="sandbox"]') as HTMLElement;
    expect(sandboxItem.querySelector('[data-shape="cross"]')).not.toBeNull();
    expect(within(sandboxItem).getByText('Failing')).toBeTruthy();
  });

  it('t03_shows_warning_count_in_warning_color_when_no_checks_fail', async () => {
    const warningsOnly: Diagnostic = {
      checks: [
        { id: 'server', state: 'ok', detail: 'ok' },
        { id: 'backup', state: 'warning', detail: 'no backup', fix: 'wzdr backup' },
        { id: 'dispatcher', state: 'warning', detail: 'paused', fix: 'wzdr setting set dispatcher.paused off' },
      ],
    };

    renderDiagnostic(warningsOnly);

    const summary = await screen.findByTestId('diagnostic-summary');
    expect(summary.textContent).toContain('2 warnings');
    expect(summary.querySelector('[data-shape="bars"]')).not.toBeNull();
    expect(summary.style.color).toBe('var(--wz-warning)');
  });
});
