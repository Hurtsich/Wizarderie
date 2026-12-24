import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DispatcherStatus } from '../api/types';
import { StatusBar } from './StatusBar';

afterEach(() => {
  cleanup();
});

const sampleStatus: DispatcherStatus = {
  paused: false,
  max_runs: 3,
  running: 1,
  harnesses: [
    {
      id: 'claude-code',
      available: true,
      version: '2.1.0',
      detail: 'ready',
      needs_network: true,
      expected: true,
      suspension: {
        cause: 'harness_limit',
        losses: 1,
        since: 1_700_000_000_000,
        next_trial_at: 1_700_000_600_000,
      },
    },
  ],
  sandbox: { backend: 'bubblewrap', ok: true, detail: 'ok' },
  lead: { present: true, armed: true, pending: 2 },
};

describe('StatusBar', () => {
  it('shows dispatcher, harness suspension, sandbox, lead and resume button for human only', () => {
    const onResume = vi.fn();
    render(
      <StatusBar
        status={sampleStatus}
        actor={{ type: 'human' }}
        onResumeHarness={onResume}
      />,
    );
    expect(screen.getByText('Active')).toBeTruthy();
    expect(screen.getByText('1/3 runs')).toBeTruthy();
    expect(screen.getByText('claude-code')).toBeTruthy();
    expect(screen.getByText('bubblewrap')).toBeTruthy();
    expect(screen.getByText('watching')).toBeTruthy();
    expect(screen.getByText('2 pending')).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Resume' }));
    expect(onResume).toHaveBeenCalledWith('claude-code');

    cleanup();
    render(<StatusBar status={sampleStatus} actor={{ type: 'lead' }} onResumeHarness={onResume} />);
    expect(screen.queryByRole('button', { name: 'Resume' })).toBeNull();
  });
});

describe('StatusBar, a harness that is not available', () => {
  const unavailable = (id: string, code: 'not_signed_in' | 'not_installed', expected: boolean) => ({
    id,
    available: false,
    version: null,
    detail: '',
    reason: { code },
    needs_network: true,
    suspension: null,
    expected,
  });

  it('is_an_alarm_only_when_the_board_counts_on_it', () => {
    render(
      <StatusBar
        status={{
          ...sampleStatus,
          harnesses: [
            unavailable('claude-code', 'not_signed_in', true),
            unavailable('hermes', 'not_signed_in', false),
            unavailable('agy', 'not_installed', false),
          ],
        }}
      />,
    );
    const shown = [...document.querySelectorAll<HTMLElement>('[data-harness]')].map((chip) => [
      chip.dataset.harness,
      chip.dataset.state,
      chip.textContent,
      chip.style.color,
    ]);
    expect(shown).toEqual([
      ['claude-code', 'failing', 'claude-codeunavailable', 'var(--wz-danger)'],
      ['hermes', 'unused', 'hermesnot connected', 'var(--wz-text-muted)'],
      ['agy', 'unused', 'agynot installed', 'var(--wz-text-muted)'],
    ]);
  });
});
