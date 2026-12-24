import type { Run } from '../../api/types';
import { t } from '../../i18n';
import { cost, tokens } from '../settings/format';

/**
 * What a run took: all its tokens, what they are made of, and what it cost when the harness says it. Most of a
 * session is read from the provider's cache: without it, the numbers told a hundredth of the work.
 */
export function RunUsage({ run }: { run: Run }) {
  // A merge has no session.
  if (!run.harness) return null;
  const { input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_usd } = run.usage;
  const cache = cache_read_tokens + cache_write_tokens;
  const total = input_tokens + output_tokens + cache;
  if (total === 0) {
    return <span>{t(run.ended_at == null ? 'thread.usage.later' : 'thread.usage.none')}</span>;
  }
  return (
    <span data-usage={total}>
      <span className="font-medium" style={{ color: 'var(--wz-text)' }}>
        {t('thread.usage.total', { count: tokens(total) })}
      </span>
      {cost_usd == null
        ? null
        : ` ${t('thread.usage.cost', { amount: cost({ ...run.usage, runs: 1, runs_without_cost: 0 }) })}`}
      {` ${t('thread.usage.parts', {
        input: tokens(input_tokens),
        cache: tokens(cache),
        output: tokens(output_tokens),
      })}`}
    </span>
  );
}
