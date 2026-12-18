import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SetupState } from '../../api/types';
import { SetupBlock } from './SetupBlock';

const INCOMPLETE: SetupState = {
  complete: false,
  steps: [
    { id: 'sandbox', done: true, detail: 'the self-test passes', fix: '' },
    { id: 'git', done: true, detail: 'git runs', fix: '' },
    { id: 'lead', done: false, detail: 'claude-code is not installed', fix: 'wzdr setup' },
    { id: 'agents', done: false, detail: 'no harness logged in', fix: 'wzdr harness login claude-code' },
    { id: 'roles', done: true, detail: 'every active role has its harness', fix: '' },
    { id: 'project', done: false, detail: 'no project yet', fix: 'wzdr init, in a repository' },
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

    // Three undone steps show cross marks, details, and copyable fix commands.
    for (const [id, fix] of [
      ['lead', 'wzdr setup'],
      ['agents', 'wzdr harness login claude-code'],
      ['project', 'wzdr init, in a repository'],
    ]) {
      const item = container.querySelector(`[data-setup-step="${id}"]`) as HTMLElement;
      expect(item.getAttribute('data-setup-done')).toBe('false');
      expect(item.querySelector('[data-shape="cross"]')).not.toBeNull();
      expect(within(item).getByText(fix)).toBeTruthy();
      expect(within(item).getByRole('button', { name: `Copy command: ${fix}` })).toBeTruthy();
    }

    // Copy button copies the command.
    fireEvent.click(screen.getByRole('button', { name: 'Copy command: wzdr setup' }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith('wzdr setup'));

    // In the desktop shell: the "Open the assistant" button goes to /lead; no terminal sentence.
    expect(screen.queryByText('Run wzdr setup in a terminal.')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Open the assistant' }));
    expect(screen.getByTestId('lead-route')).toBeTruthy();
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
