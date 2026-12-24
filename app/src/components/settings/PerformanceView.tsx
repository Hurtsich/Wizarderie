import { useState } from 'react';
import { usePerformance } from '../../api/hooks';
import type { Stats } from '../../api/types';
import { dateLocale, t } from '../../i18n';
import { PeriodChoice } from './ConsumptionView';
import { DayBars, dayLabel, localDays } from './DayBars';
import { duration } from './format';

export const PERFORMANCE_PERIODS = [7, 30, 90] as const;
type Period = (typeof PERFORMANCE_PERIODS)[number];

const FIGURES = ['cycle', 'review_wait', 'validation_wait', 'merge_wait', 'answer_wait'] as const;

function Figure({ name, stats }: { name: (typeof FIGURES)[number]; stats: Stats }) {
  return (
    <div
      data-figure={name}
      className="flex flex-col gap-1 p-3"
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius-lg)',
      }}
    >
      <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
        {t(`insights.perf.${name}`)}
      </h4>
      {stats.count > 0 ? (
        <p className="text-sm" style={{ color: 'var(--wz-text)' }}>
          {t('insights.perf.figure', {
            median: duration(stats.median_secs),
            p90: duration(stats.p90_secs),
            max: duration(stats.max_secs),
          })}
        </p>
      ) : (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.format.none')}
        </p>
      )}
      <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
        {t(
          (dateLocale() === 'fr' ? stats.count <= 1 : stats.count === 1)
            ? 'insights.perf.countOne'
            : 'insights.perf.count',
          { count: stats.count },
        )}
      </p>
    </div>
  );
}

export function PerformanceView() {
  const [days, setDays] = useState<Period>(30);
  const { data, isError } = usePerformance(days);

  const perDay = new Map((data?.merged_per_day ?? []).map((d) => [d.day, d.count]));
  const tzOffset = -new Date().getTimezoneOffset();
  const bars = data
    ? localDays(data.from, Math.max(data.from, data.to - 1), tzOffset).map((day, i, all) => ({
        day,
        value: perDay.get(day) ?? 0,
        label: dayLabel(day, tzOffset),
        current: i === all.length - 1,
      }))
    : [];

  return (
    <section data-settings-tab="performance" className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('settings.tabs.performance')}
        </h3>
        <PeriodChoice
          periods={PERFORMANCE_PERIODS}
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
          {t('insights.perf.truncated')}
        </p>
      ) : null}
      {data ? (
        <>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
            {FIGURES.map((name) => (
              <Figure key={name} name={name} stats={data[name]} />
            ))}
          </div>
          <div className="flex flex-col gap-2">
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
                {t('insights.perf.perDay')}
              </h4>
              {bars.length > 0 ? (
                <span data-day-note className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                  {t('insights.day.localNote', { day: bars[bars.length - 1].label })}
                </span>
              ) : null}
            </div>
            <DayBars
              days={bars}
              unit={{ one: t('insights.unit.cardsOne'), many: t('insights.unit.cards') }}
            />
          </div>
          <div className="flex flex-col gap-2">
            <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
              {t('insights.perf.runs')}
            </h4>
            {data.runs.length === 0 ? (
              <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
                {t('insights.perf.noRuns')}
              </p>
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full text-left text-sm" style={{ color: 'var(--wz-text)' }}>
                  <thead style={{ color: 'var(--wz-text-muted)' }}>
                    <tr>
                      <th scope="col" className="whitespace-nowrap py-1 pr-3">{t('insights.col.kind')}</th>
                      <th scope="col" className="whitespace-nowrap py-1 pr-3">{t('insights.col.harness')}</th>
                      <th scope="col" className="whitespace-nowrap py-1 pr-3">{t('insights.col.role')}</th>
                      <th scope="col" className="whitespace-nowrap py-1 pr-3">{t('insights.col.runs')}</th>
                      <th scope="col" className="whitespace-nowrap py-1 pr-3">{t('insights.col.median')}</th>
                      <th scope="col" className="whitespace-nowrap py-1 pr-3">{t('insights.col.p90')}</th>
                      <th scope="col" className="py-1">{t('insights.col.max')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {data.runs.map((r) => (
                      <tr
                        key={`${r.kind}/${r.harness ?? ''}/${r.role ?? ''}`}
                        style={{ borderTop: '1px solid var(--wz-border)' }}
                      >
                        <td className="py-1 pr-3">{t(`home.sessions.kind.${r.kind}`)}</td>
                        <td className="py-1 pr-3">{r.harness ?? t('settings.format.none')}</td>
                        <td className="py-1 pr-3">{r.role ?? t('settings.format.none')}</td>
                        <td className="py-1 pr-3">{r.stats.count}</td>
                        <td className="whitespace-nowrap py-1 pr-3">{duration(r.stats.median_secs)}</td>
                        <td className="whitespace-nowrap py-1 pr-3">{duration(r.stats.p90_secs)}</td>
                        <td className="whitespace-nowrap py-1">{duration(r.stats.max_secs)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        </>
      ) : null}
    </section>
  );
}
