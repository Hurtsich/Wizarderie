import type { Run } from '../../api/types';

/** A run that ended well, for the tests of this folder. */
export const run = (over: Partial<Run> = {}): Run => ({
  id: 12,
  card_id: 7,
  kind: 'work',
  role: 'worker',
  instance: 1,
  harness: 'claude-code',
  entry_seq: 1,
  session: null,
  resumed_from: null,
  sandboxed: true,
  trial: false,
  started_at: 1_700_000_000_000,
  ended_at: 1_700_000_100_000,
  outcome: 'succeeded',
  cause: null,
  note: null,
  reset_at: null,
  head_sha: null,
  usage: { input_tokens: 0, output_tokens: 0, cache_read_tokens: 0, cache_write_tokens: 0, cost_usd: null },
  ...over,
});
