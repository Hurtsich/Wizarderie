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

/** The same board with the notes the server sends beside its sentences, as a French page reads it. */
const NOTED_CHECKS: Diagnostic = {
  checks: [
    {
      id: 'server',
      state: 'ok',
      detail: 'version 0.4.0, schema 8, running for 10 s',
      note: { code: 'server', version: '0.4.0', schema: 8, running_secs: 10 },
    },
    {
      id: 'database',
      state: 'ok',
      detail: '100 bytes, and 0 bytes in the write-ahead file',
      note: { code: 'database', db_bytes: 100, wal_bytes: 0 },
    },
    {
      id: 'backup',
      state: 'warning',
      detail: 'there is no backup',
      fix: 'wzdr backup',
      note: { code: 'backup', hours: null },
    },
    {
      id: 'dispatcher',
      state: 'warning',
      detail: 'the dispatcher is paused',
      fix: 'wzdr setting set dispatcher.paused off',
      note: { code: 'dispatcher_paused' },
    },
    {
      id: 'sandbox',
      state: 'failing',
      detail: 'bwrap missing',
      note: { code: 'sandbox_failure' },
    },
    { id: 'git', state: 'ok', detail: 'git version 2.43.0' },
    {
      id: 'harness:hermes',
      state: 'failing',
      detail: 'unavailable: needs 0.23.6',
      note: { code: 'harness', reason: { code: 'too_old', needs: '0.23.6' } },
    },
    {
      id: 'skills',
      state: 'ok',
      detail: '1 skills installed',
      note: { code: 'skills', installed: 1, look_at: [] },
    },
    {
      id: 'lead',
      state: 'ok',
      detail: 'the lead session is watching',
      note: { code: 'lead', present: true, watching: true },
    },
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

  it('t04_says_the_note_in_the_page_s_language_the_detail_when_there_is_none', async () => {
    setLocale('fr');
    const { container } = renderDiagnostic(NOTED_CHECKS);
    await waitFor(() => {
      expect(container.querySelectorAll('[data-check-id]')).toHaveLength(NOTED_CHECKS.checks.length);
    });
    const said = (id: string) =>
      (container.querySelector(`[data-check-id="${id}"]`) as HTMLElement).textContent ?? '';

    expect(said('server')).toContain('version 0.4.0, schéma 8, en marche depuis 10 s');
    expect(said('database')).toContain('100 octets, et 0 octet dans le fichier write-ahead');
    expect(said('backup')).toContain('aucune sauvegarde');
    expect(said('dispatcher')).toContain('le répartiteur est en pause');
    // A harness's reason, as the incidents page says it.
    expect(said('harness:hermes')).toContain('il faut la version 0.23.6 au moins');
    // The unit is said at 1 as French says it.
    expect(said('skills')).toContain('1 compétence installée');
    expect(said('lead')).toContain('la session du lead veille');
    // The sandbox's own message is wrapped, as the setup page wraps it.
    expect(said('sandbox')).toContain('Le bac à sable ne fonctionne pas : bwrap missing');
    // A value stays as the server said it.
    expect(said('git')).toContain('git version 2.43.0');
  });

  it('t04_says_the_note_in_english_too_with_the_page_s_own_plural', async () => {
    const { container } = renderDiagnostic(NOTED_CHECKS);
    await waitFor(() => {
      expect(container.querySelectorAll('[data-check-id]')).toHaveLength(NOTED_CHECKS.checks.length);
    });
    const said = (id: string) =>
      (container.querySelector(`[data-check-id="${id}"]`) as HTMLElement).textContent ?? '';

    expect(said('server')).toContain('version 0.4.0, schema 8, running for 10 s');
    // Zero takes the plural in English, one the singular.
    expect(said('database')).toContain('100 bytes, and 0 bytes in the write-ahead file');
    expect(said('backup')).toContain('there is no backup');
    expect(said('skills')).toContain('1 skill installed');
    expect(said('lead')).toContain("the lead's session is watching");
  });
});
