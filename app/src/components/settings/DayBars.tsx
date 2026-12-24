import { dateLocale, t } from '../../i18n';

const DAY_MS = 86_400_000;

/** The days from the one holding `from` to the one holding `to`, inclusive, aligned to `tzOffsetMinutes` east of UTC. */
export function localDays(from: number, to: number, tzOffsetMinutes = -new Date().getTimezoneOffset()): number[] {
  const offsetMs = tzOffsetMinutes * 60_000;
  const first = Math.floor((from + offsetMs) / DAY_MS) * DAY_MS - offsetMs;
  const last = Math.floor((to + offsetMs) / DAY_MS) * DAY_MS - offsetMs;
  const days: number[] = [];
  for (let day = first; day <= last; day += DAY_MS) days.push(day);
  return days;
}

/** A day worded in the language and fixed offset used to align the day bucket. */
export function dayLabel(day: number, tzOffsetMinutes = -new Date().getTimezoneOffset()): string {
  return new Date(day + tzOffsetMinutes * 60_000).toLocaleDateString(dateLocale(), {
    month: 'short',
    day: 'numeric',
    timeZone: 'UTC',
  });
}

export interface DayBar {
  /** Midnight of the day in the user's timezone, in milliseconds. */
  day: number;
  value: number;
  /** The day, worded: said to assistive technology and shown on focus. */
  label: string;
  /** True for the current day, still in progress. */
  current?: boolean;
}

export type DayBarUnit = string | { one: string; many: string };

function unitFor(unit: DayBarUnit, value: number, locale: string): string {
  if (typeof unit === 'string') return unit;
  const singular = locale === 'fr' ? value <= 1 : value === 1;
  return singular ? unit.one : unit.many;
}

/**
 * A bar a day. The tallest is the scale; there is no axis to decode: each bar says its own figure to assistive
 * technology and shows it on focus or hover. A day with nothing is a thin mark, never a missing bar.
 */
export function DayBars({ days, unit }: { days: DayBar[]; unit: DayBarUnit }) {
  const scale = Math.max(0, ...days.map((d) => d.value));
  const locale = dateLocale();
  const colon = locale === 'fr' ? ' : ' : ': ';
  return (
    <ul
      data-day-bars
      className="flex h-28 items-end gap-1 overflow-x-auto pt-6"
      style={{ borderBottom: '1px solid var(--wz-border)' }}
    >
      {days.map((d) => {
        const ratio = scale > 0 ? d.value / scale : 0;
        const label = d.current ? `${d.label} (${t('insights.day.inProgress')})` : d.label;
        const figure = `${label}${colon}${d.value.toLocaleString(locale)} ${unitFor(unit, d.value, locale)}`;
        return (
          <li
            key={d.day}
            data-day-bar={d.day}
            data-current={d.current ? 'true' : undefined}
            tabIndex={0}
            title={figure}
            className="group relative flex h-full min-w-2 flex-1 flex-col justify-end"
          >
            <span className="sr-only">{figure}</span>
            <span
              aria-hidden="true"
              data-bar-fill
              className="block w-full"
              style={{
                height: d.value > 0 ? `${Math.max(ratio * 100, 2)}%` : '2px',
                backgroundColor: d.value > 0 ? 'var(--wz-accent)' : 'var(--wz-border-strong)',
                borderRadius: 'var(--wz-radius-sm) var(--wz-radius-sm) 0 0',
                opacity: d.current ? 0.65 : undefined,
              }}
            />
            <span
              aria-hidden="true"
              className="pointer-events-none absolute bottom-full left-1/2 z-10 mb-1 hidden -translate-x-1/2 whitespace-nowrap px-2 py-1 text-xs group-hover:block group-focus:block"
              style={{
                backgroundColor: 'var(--wz-surface)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {figure}
            </span>
          </li>
        );
      })}
    </ul>
  );
}
