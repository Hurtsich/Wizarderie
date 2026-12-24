import { cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { Run } from '../../api/types';
import { setLocale } from '../../i18n';
import { RunUsage } from './RunUsage';
import { run } from './run.fixture';

const told = (over: Partial<Run>) => render(<RunUsage run={run(over)} />).container.textContent;
const usage = {
  input_tokens: 12,
  output_tokens: 2_284,
  cache_read_tokens: 61_000,
  cache_write_tokens: 9_000,
  cost_usd: 0.0731,
};

afterEach(() => {
  cleanup();
  setLocale('en');
});

describe('RunUsage', () => {
  it('t05_the_total_counts_the_cache_and_the_cost_follows', () => {
    expect(told({ usage })).toBe('72.3 k tokens · $0.07 · input 12, cache 70.0 k, output 2.3 k');
    cleanup();
    setLocale('fr');
    expect(told({ usage })).toBe('72.3 k jetons · $0.07 · entrée 12, cache 70.0 k, sortie 2.3 k');
  });

  it('t05_an_unknown_cost_is_not_told', () => {
    expect(told({ usage: { ...usage, cost_usd: null } })).toBe(
      '72.3 k tokens · input 12, cache 70.0 k, output 2.3 k',
    );
  });

  it('t05_no_count_is_not_a_zero', () => {
    expect(told({ ended_at: null, outcome: null })).toBe('Tokens: counted at the end of a turn');
    cleanup();
    expect(told({})).toBe('Tokens: no count received');
    cleanup();
    expect(told({ harness: null, kind: 'merge' })).toBe('');
  });
});
