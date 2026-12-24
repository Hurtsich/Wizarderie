import { useState } from 'react';
import { useConsumption } from '../../api/hooks';
import type { QuotaWindow, UsageRow, UsageSum } from '../../api/types';
import { t } from '../../i18n';
import { DayBars, dayLabel, localDays } from './DayBars';
import { cost, duration, share, tokens, windowTitle } from './format';

export const CONSUMPTION_PERIODS = [1, 7, 30] as const;
type Period = (typeof CONSUMPTION_PERIODS)[number];

const EMPTY: UsageSum = {
  input_tokens: 0,
  output_tokens: 0,
  cache_read_tokens: 0,
  cache_write_tokens: 0,
  cost_usd: null,
  runs: 0,
  runs_without_cost: 0,
};

/** The sum of two sums: a cost is summed only where it was given, so that « unknown » survives. */
function add(a: UsageSum, b: UsageSum): UsageSum {
  const costs = [a.cost_usd, b.cost_usd].filter((c): c is number => typeof c === 'number');
  return {
    input_tokens: a.input_tokens + b.input_tokens,
    output_tokens: a.output_tokens + b.output_tokens,
    cache_read_tokens: a.cache_read_tokens + b.cache_read_tokens,
    cache_write_tokens: a.cache_write_tokens + b.cache_write_tokens,
    cost_usd: costs.length > 0 ? costs.reduce((x, y) => x + y, 0) : null,
    runs: a.runs + b.runs,
    runs_without_cost: a.runs_without_cost + b.runs_without_cost,
  };
}

/** The rows of one harness and role, whatever their day. */
function byRole(rows: UsageRow[]): { harness: string; role: string | null; sum: UsageSum }[] {
  const groups = new Map<string, { harness: string; role: string | null; sum: UsageSum }>();
  for (const row of rows) {
    const role = row.role ?? null;
    const key = `${row.harness}\u0000${role ?? ''}`;
    const group = groups.get(key) ?? { harness: row.harness, role, sum: EMPTY };
    group.sum = add(group.sum, row.sum);
    groups.set(key, group);
  }
  return [...groups.values()].sort(
    (a, b) => a.harness.localeCompare(b.harness) || (a.role ?? '').localeCompare(b.role ?? ''),
  );
}

function windowText(w: QuotaWindow, now: number): string {
  const name = windowTitle(w);
  if (w.reset_at === null || w.reset_at === undefined) {
    return t('insights.cons.windowNoReset', { name, share: share(w.used) });
  }
  const left = (w.reset_at - now) / 1000;
  return t('insights.cons.window', {
    name,
    share: share(w.used),
    reset: left > 0 ? duration(left) : t('insights.cons.resetPast'),
  });
}

export function PeriodChoice({ periods, value, onChange }: { periods: readonly number[]; value: number; onChange: (n: number) => void }) {
  return (
    <div role="group" aria-label={t('insights.period')} className="flex gap-1">
      {periods.map((n) => (
        <button
          key={n}
          type="button"
          aria-pressed={value === n}
          onClick={() => onChange(n)}
          className="px-2 py-1 text-xs font-medium"
          style={{
            borderRadius: 'var(--wz-radius)',
            border: '1px solid var(--wz-border)',
            backgroundColor: value === n ? 'var(--wz-accent)' : 'var(--wz-surface)',
            color: value === n ? 'var(--wz-text-inverse)' : 'var(--wz-text)',
          }}
        >
          {t('insights.days', { n })}
        </button>
      ))}
    </div>
  );
}

export function ConsumptionView() {
  const [days, setDays] = useState<Period>(7);
  const { data, isError } = useConsumption(days);
  const now = Date.now();

  const harnesses = (data?.harnesses ?? []).filter((h) => h.total.runs > 0);
  const perDay = new Map<number, number>();
  for (const row of data?.rows ?? []) {
    perDay.set(row.day, (perDay.get(row.day) ?? 0) + row.sum.input_tokens + row.sum.output_tokens);
  }
  const tzOffset = -new Date().getTimezoneOffset();
  const bars = data
    ? localDays(data.from, Math.max(data.from, data.to - 1), tzOffset).map((day, i, all) => ({
        day,
        value: perDay.get(day) ?? 0,
        label: dayLabel(day, tzOffset),
        current: i === all.length - 1,
      }))
    : [];
  const roles = byRole(data?.rows ?? []);

  return (
    <section data-settings-tab="consumption" className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('insights.cons.title')}
        </h3>
        <PeriodChoice
          periods={CONSUMPTION_PERIODS}
          value={days}
          onChange={(n) => setDays(n as Period)}
        />
      </div>
      {isError ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {t('insights.error')}
        </p>
      ) : null}
      {data?.truncated ? (
        <p role="note" data-truncated className="text-sm" style={{ color: 'var(--wz-warning)' }}>
          {t('insights.cons.truncated')}
        </p>
      ) : null}
      {data && harnesses.length === 0 ? (
        <p data-empty className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('insights.cons.none')}
        </p>
      ) : null}
      {harnesses.map((h) => (
        <article
          key={h.harness}
          data-harness={h.harness}
          className="flex flex-col gap-2 p-3"
          style={{
            backgroundColor: 'var(--wz-surface)',
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius-lg)',
          }}
        >
          <h4 className="text-sm font-semibold" style={{ color: 'var(--wz-text)' }}>
            {t('insights.cons.harness', { harness: h.harness })}
          </h4>
          <p className="flex flex-wrap gap-x-4 gap-y-1 text-sm" style={{ color: 'var(--wz-text)' }}>
            <span>{t('insights.cons.input', { count: tokens(h.total.input_tokens) })}</span>
            <span>{t('insights.cons.output', { count: tokens(h.total.output_tokens) })}</span>
            <span>{t('insights.cons.cacheRead', { count: tokens(h.total.cache_read_tokens) })}</span>
            <span>{t('insights.cons.cacheWrite', { count: tokens(h.total.cache_write_tokens) })}</span>
          </p>
          <p className="flex flex-wrap gap-x-4 gap-y-1 text-sm" style={{ color: 'var(--wz-text)' }}>
            <span data-cost>{t('insights.cons.cost', { cost: cost(h.total) })}</span>
            <span>{t(h.total.runs <= 1 ? 'insights.cons.runs' : 'insights.cons.runsMany', { count: h.total.runs })}</span>
            {h.total.runs_without_cost > 0 ? (
              <span style={{ color: 'var(--wz-text-muted)' }}>
                {t('insights.cons.withoutCost', { count: h.total.runs_without_cost })}
              </span>
            ) : null}
          </p>
          {h.windows.length > 0 ? (
            <ul aria-label={t('insights.cons.windows')} className="flex flex-col text-xs" style={{ color: 'var(--wz-text-muted)' }}>
              {h.windows.map((w) => (
                <li key={w.name}>{windowText(w, now)}</li>
              ))}
            </ul>
          ) : null}
        </article>
      ))}
      {data && harnesses.length > 0 ? (
        <>
          <div className="flex flex-col gap-2">
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
                {t('insights.cons.perDay')}
              </h4>
              {bars.length > 0 ? (
                <span data-day-note className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                  {t('insights.day.localNote', { day: bars[bars.length - 1].label })}
                </span>
              ) : null}
            </div>
            <DayBars
              days={bars}
              unit={{ one: t('insights.unit.tokensOne'), many: t('insights.unit.tokens') }}
            />
          </div>
          <div className="flex flex-col gap-2">
            <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
              {t('insights.cons.byRole')}
            </h4>
            <div className="overflow-x-auto">
              <table className="w-full text-left text-sm" style={{ color: 'var(--wz-text)' }}>
                <thead style={{ color: 'var(--wz-text-muted)' }}>
                  <tr>
                    <th scope="col" className="py-1 pr-3">{t('insights.col.harness')}</th>
                    <th scope="col" className="py-1 pr-3">{t('insights.col.role')}</th>
                    <th scope="col" className="py-1 pr-3">{t('insights.col.runs')}</th>
                    <th scope="col" className="py-1 pr-3">{t('insights.col.input')}</th>
                    <th scope="col" className="py-1 pr-3">{t('insights.col.output')}</th>
                    <th scope="col" className="py-1">{t('insights.col.cost')}</th>
                  </tr>
                </thead>
                <tbody>
                  {roles.map((r) => (
                    <tr key={`${r.harness}/${r.role ?? ''}`} style={{ borderTop: '1px solid var(--wz-border)' }}>
                      <td className="py-1 pr-3">{r.harness}</td>
                      <td className="py-1 pr-3">{r.role ?? t('settings.format.none')}</td>
                      <td className="py-1 pr-3">{r.sum.runs}</td>
                      <td className="py-1 pr-3">{tokens(r.sum.input_tokens)}</td>
                      <td className="py-1 pr-3">{tokens(r.sum.output_tokens)}</td>
                      <td className="py-1">{cost(r.sum)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </>
      ) : null}
    </section>
  );
}
