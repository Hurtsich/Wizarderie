import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SetupState } from '../../api/types';
import { setLocale } from '../../i18n';
import { SetupBlock } from './SetupBlock';

const INCOMPLETE: SetupState = {
  complete: false,
  steps: [
    { id: 'sandbox', done: true, detail: 'the self-test passes', commands: [] },
    { id: 'git', done: true, detail: 'git runs', commands: [] },
    {
      id: 'lead',
      done: false,
      detail: 'claude-code: not installed',
      why: {
        code: 'lead_unavailable',
        problem: { harness: 'claude-code', detail: 'no `claude` program', reason: { code: 'not_installed' } },
      },
      commands: ['wzdr setup'],
    },
    {
      id: 'agents',
      done: false,
      detail: 'run `wzdr harness login claude-code`',
      why: {
        code: 'no_agent_harness',
        problems: [
          { harness: 'claude-code', detail: 'run `wzdr harness login claude-code`', reason: { code: 'not_signed_in' } },
          { harness: 'hermes', detail: 'a plug-in failed', reason: null },
        ],
      },
      commands: ['wzdr harness login claude-code', 'wzdr harness login hermes'],
    },
    { id: 'roles', done: true, detail: 'every active role has its harness', commands: [] },
    {
      id: 'project',
      done: false,
      detail: 'no project yet',
      why: { code: 'no_project' },
      commands: ['wzdr init'],
    },
  ],
};

function show(inShell: boolean) {
  return render(
    <MemoryRouter initialEntries={['/']}>
      <Routes>
        <Route path="/" element={<SetupBlock state={INCOMPLETE} inShell={inShell} />} />
        <Route path="/lead" element={<div data-testid="lead-route">Lead page</div>} />
      </Routes>
    </MemoryRouter>,
  );
}

describe('SetupBlock', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('t01_renders_undone_steps_with_fixes_done_as_marks_and_shell_action', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText },
      configurable: true,
    });

    const { container } = show(true);

    // Done steps show check marks and no fix/detail.
    for (const id of ['sandbox', 'git', 'roles']) {
      const item = container.querySelector(`[data-setup-step="${id}"]`) as HTMLElement;
      expect(item.getAttribute('data-setup-done')).toBe('true');
      expect(item.querySelector('[data-shape="check"]')).not.toBeNull();
      expect(within(item).queryByRole('button')).toBeNull();
    }

    // Undone steps show cross marks, and one copy button for each command, runnable as it is.
    for (const [id, commands] of [
      ['lead', ['wzdr setup']],
      ['agents', ['wzdr harness login claude-code', 'wzdr harness login hermes']],
      ['project', ['wzdr init']],
    ] as const) {
      const item = container.querySelector(`[data-setup-step="${id}"]`) as HTMLElement;
      expect(item.getAttribute('data-setup-done')).toBe('false');
      expect(item.querySelector('[data-shape="cross"]')).not.toBeNull();
      for (const command of commands) {
        expect(within(item).getByText(command)).toBeTruthy();
        expect(within(item).getByRole('button', { name: `Copy command: ${command}` })).toBeTruthy();
      }
      expect(within(item).getAllByRole('button')).toHaveLength(commands.length);
    }

    // Copy button copies the command.
    fireEvent.click(screen.getByRole('button', { name: 'Copy command: wzdr setup' }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith('wzdr setup'));

    // In the desktop shell: the "Open the assistant" button goes to /lead; no terminal sentence.
    expect(screen.queryByText('Run wzdr setup in a terminal.')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Open the assistant' }));
    expect(screen.getByTestId('lead-route')).toBeTruthy();
  });

  it('t03_writes_what_is_missing_in_french_from_the_codes', () => {
    setLocale('fr');
    const { container } = show(false);
    const agents = container.querySelector('[data-setup-step="agents"]') as HTMLElement;
    expect(within(agents).getByText('claude-code : non connecté pour les agents de l’outil')).toBeTruthy();
    // A cause with no code keeps the probe's own words.
    expect(within(agents).getByText('hermes : a plug-in failed')).toBeTruthy();
    expect(agents.textContent).not.toContain('`');
    setLocale('en');
  });

  it('t01_outside_shell_shows_terminal_sentence_without_assistant_button', () => {
    show(false);
    expect(screen.getByText('Run wzdr setup in a terminal.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Open the assistant' })).toBeNull();
  });

  it('t02_does_not_mark_copied_when_clipboard_api_is_absent', () => {
    Object.defineProperty(navigator, 'clipboard', {
      value: undefined,
      configurable: true,
    });
    show(true);
    const btn = screen.getByRole('button', { name: 'Copy command: wzdr setup' });
    fireEvent.click(btn);
    expect(btn.textContent).toBe('Copy');
  });
});
