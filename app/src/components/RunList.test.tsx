import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Run } from '../api/types';
import { RunList } from './RunList';

afterEach(() => {
  cleanup();
});

const usage = {
  input_tokens: 0,
  output_tokens: 0,
  cache_read_tokens: 0,
  cache_write_tokens: 0,
  cost_usd: null,
} as const;

function mergeRun(over: Partial<Run>): Run {
  return {
    id: 8,
    card_id: 3,
    kind: 'merge',
    role: null,
    instance: null,
    harness: null,
    entry_seq: 2,
    session: null,
    resumed_from: null,
    sandboxed: true,
    trial: false,
    started_at: 1_700_000_000_000,
    ended_at: 1_700_000_060_000,
    outcome: 'failed',
    cause: 'verify_failed',
    note: null,
    verify: null,
    reset_at: null,
    head_sha: null,
    usage,
    ...over,
  } as Run;
}

describe('RunList', () => {
  it('says the check that failed in the page\'s language: command, exit code, output', () => {
    const onStopRun = vi.fn(async () => {});
    const onMessageRun = vi.fn(async () => {});
    render(
      <RunList
        runs={[
          mergeRun({
            verify: { command: 'make check', exit_code: 1, output: 'make: *** [check] Error 1' },
          }),
        ]}
        actor={{ type: 'human' }}
        onStopRun={onStopRun}
        onMessageRun={onMessageRun}
      />,
    );
    const block = screen.getByText('Command: make check').closest('[data-run-verify]');
    expect(block).toBeTruthy();
    expect(screen.getByText('Exit code: 1')).toBeTruthy();
    expect(screen.getByText('Output (last lines)')).toBeTruthy();
    expect(screen.getByText('make: *** [check] Error 1')).toBeTruthy();
    // The cause badge already says the cause: the note's own sentence is not shown twice.
    expect(screen.queryByText(/The run ended/)).toBeNull();
  });

  it('says "no output" when the failed check said nothing', () => {
    const onStopRun = vi.fn(async () => {});
    const onMessageRun = vi.fn(async () => {});
    render(
      <RunList
        runs={[mergeRun({ verify: { command: 'false', exit_code: 1, output: '' } })]}
        actor={{ type: 'human' }}
        onStopRun={onStopRun}
        onMessageRun={onMessageRun}
      />,
    );
    expect(screen.getByText('Command: false')).toBeTruthy();
    expect(screen.getByText('Exit code: 1')).toBeTruthy();
    expect(screen.getByText('no output')).toBeTruthy();
  });

  it('keeps showing a run\'s note as it is when no check failed it', () => {
    const onStopRun = vi.fn(async () => {});
    const onMessageRun = vi.fn(async () => {});
    render(
      <RunList
        runs={[
          mergeRun({ outcome: 'failed', cause: 'rebase_conflict', note: 'CONFLICT in a.txt' }),
        ]}
        actor={{ type: 'human' }}
        onStopRun={onStopRun}
        onMessageRun={onMessageRun}
      />,
    );
    expect(screen.getByText('CONFLICT in a.txt')).toBeTruthy();
    expect(screen.queryByText(/Command:/)).toBeNull();
  });
});
