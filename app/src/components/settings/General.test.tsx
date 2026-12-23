import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Project, Settings } from '../../api/types';
import { getLocale, setLocale } from '../../i18n';
import { getThemeMode, setThemeMode } from '../../theme';
import { ThemeSwitch } from '../ThemeSwitch';
import { General } from './General';

const INITIAL_SETTINGS: Settings = {
  paused: false,
  max_runs: 4,
  run_max_secs: 10800,
  verify_max_secs: 600,
  keep_days: 30,
  delegation: false,
  cross_harness: 'prefer',
  ui_language: 'en',
  ui_theme: 'light',
  ui_location: '48.85, 2.35',
  lead_project: 'demo',
};

const PROJECTS: Project[] = [
  {
    id: 1,
    slug: 'demo',
    name: 'Demo',
    description: '',
    repo: '/tmp/demo',
    main_branch: 'main',
    verify_cmd: null,
    status: 'active',
    archived_at: null,
    builds_on: [],
    used_by: [], merge_mode: 'local',
    spec_version: 0,
    created_at: 1,
  },
];

let currentSettings: Settings;
let putCalls: Array<{ url: string; body: { value: string } }>;

beforeEach(() => {
  setLocale('en');
  setThemeMode('light');
  currentSettings = { ...INITIAL_SETTINGS };
  putCalls = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const rawUrl = typeof input === 'string' ? input : input.toString();
      const url = new URL(rawUrl, 'http://localhost').pathname;
      const method = init?.method ?? 'GET';
      if (method === 'GET' && url === '/api/settings') {
        return new Response(JSON.stringify(currentSettings), { status: 200 });
      }
      if (method === 'GET' && url === '/api/projects') {
        return new Response(JSON.stringify(PROJECTS), { status: 200 });
      }
      if (method === 'PUT' && url.startsWith('/api/settings/')) {
        const key = decodeURIComponent(url.slice('/api/settings/'.length));
        const body = JSON.parse(String(init?.body ?? '{}')) as { value: string };
        putCalls.push({ url, body });
        if (key === 'dispatcher.max_runs' && body.value === '0') {
          return new Response(
            JSON.stringify({
              error: {
                code: 'invalid',
                message: '`0` is not a value of `dispatcher.max_runs`: give a whole number, at least 1',
              },
            }),
            { status: 400 },
          );
        }
        if (key === 'dispatcher.paused') {
          currentSettings = { ...currentSettings, paused: body.value === 'on' };
        } else if (key === 'ui.language') {
          currentSettings = { ...currentSettings, ui_language: body.value || null };
        } else if (key === 'ui.theme') {
          currentSettings = { ...currentSettings, ui_theme: body.value || null };
        }
        return new Response(JSON.stringify(currentSettings), { status: 200 });
      }
      return new Response('{}', { status: 404 });
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderGeneral(canEdit: boolean, withHeaderTheme = false) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      {withHeaderTheme ? <ThemeSwitch isUser={canEdit} /> : null}
      <General canEdit={canEdit} />
    </QueryClientProvider>,
  );
}

describe('General settings', () => {
  it('t01_shows_values_saves_pause_once_shows_refusal_on_zero_and_is_readonly_for_lead', async () => {
    renderGeneral(true);

    const maxRuns = (await screen.findByLabelText('Max concurrent runs')) as HTMLInputElement;
    expect(maxRuns.value).toBe('4');
    // Durations are read in hours and minutes; no field for seconds when there are none.
    expect((screen.getAllByLabelText('h')[0] as HTMLInputElement).value).toBe('3');
    expect((screen.getAllByLabelText('min')[0] as HTMLInputElement).value).toBe('0');
    expect((screen.getAllByLabelText('h')[1] as HTMLInputElement).value).toBe('0');
    expect((screen.getAllByLabelText('min')[1] as HTMLInputElement).value).toBe('10');
    expect(screen.queryByLabelText('s')).toBeNull();
    expect(((await screen.findByLabelText('Keep run logs (days)')) as HTMLInputElement).value).toBe('30');
    expect(((await screen.findByLabelText('Cross-harness review')) as HTMLSelectElement).value).toBe('prefer');
    expect(((await screen.findByLabelText('Sun location')) as HTMLInputElement).value).toBe('48.85, 2.35');
    expect(((await screen.findByLabelText('Lead default project')) as HTMLSelectElement).value).toBe('demo');

    const pause = screen.getByLabelText('Pause dispatcher') as HTMLInputElement;
    expect(pause.checked).toBe(false);
    fireEvent.click(pause);
    await waitFor(() => expect(putCalls).toHaveLength(1));
    expect(putCalls[0]).toEqual({ url: '/api/settings/dispatcher.paused', body: { value: 'on' } });

    fireEvent.change(maxRuns, { target: { value: '0' } });
    fireEvent.blur(maxRuns);
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('at least 1');
    expect(maxRuns.value).toBe('0');

    const callsBeforeRevert = putCalls.length;
    fireEvent.change(maxRuns, { target: { value: '4' } });
    fireEvent.blur(maxRuns);
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(putCalls).toHaveLength(callsBeforeRevert);

    cleanup();
    putCalls = [];
    renderGeneral(false);
    const leadMaxRuns = (await screen.findByLabelText('Max concurrent runs')) as HTMLInputElement;
    expect(leadMaxRuns.disabled).toBe(true);
    const leadPause = screen.getByLabelText('Pause dispatcher') as HTMLInputElement;
    expect(leadPause.disabled).toBe(true);
    fireEvent.click(leadPause);
    fireEvent.blur(leadMaxRuns);
    expect(putCalls).toHaveLength(0);
  });

  it('t03_a_duration_is_saved_in_seconds_once_the_focus_leaves_both_fields', async () => {
    currentSettings = { ...currentSettings, verify_max_secs: 90 };
    renderGeneral(true);
    await screen.findByLabelText('Max concurrent runs');
    const [runHours, verifyHours] = screen.getAllByLabelText('h') as HTMLInputElement[];
    const [runMinutes, verifyMinutes] = screen.getAllByLabelText('min') as HTMLInputElement[];

    // A value with seconds keeps a field for them, and leaving it unchanged saves nothing.
    expect((screen.getByLabelText('s') as HTMLInputElement).value).toBe('30');
    fireEvent.blur(verifyMinutes, { relatedTarget: document.body });
    fireEvent.blur(verifyHours, { relatedTarget: document.body });
    expect(putCalls).toHaveLength(0);

    // Moving between the fields of one duration saves nothing yet.
    fireEvent.change(runHours, { target: { value: '1' } });
    fireEvent.blur(runHours, { relatedTarget: runMinutes });
    expect(putCalls).toHaveLength(0);
    fireEvent.change(runMinutes, { target: { value: '30' } });
    fireEvent.blur(runMinutes, { relatedTarget: document.body });
    await waitFor(() => expect(putCalls).toHaveLength(1));
    expect(putCalls[0]).toEqual({ url: '/api/settings/run.max_secs', body: { value: '5400' } });
  });

  it('t02_language_and_theme_stay_synced_with_header', async () => {
    renderGeneral(true, true);

    const langSelect = (await screen.findByLabelText('Language')) as HTMLSelectElement;
    fireEvent.change(langSelect, { target: { value: 'fr' } });
    await waitFor(() => expect(getLocale()).toBe('fr'));

    const themeSelect = (await screen.findByRole('combobox', { name: 'Thème' })) as HTMLSelectElement;
    fireEvent.change(themeSelect, { target: { value: 'dark' } });
    await waitFor(() => expect(getThemeMode()).toBe('dark'));
    expect(screen.getByRole('button', { name: 'Sombre' }).getAttribute('aria-pressed')).toBe('true');

    fireEvent.click(screen.getByRole('button', { name: 'Clair' }));
    await waitFor(() => expect(themeSelect.value).toBe('light'));
  });
});
