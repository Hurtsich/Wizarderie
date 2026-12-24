import type { UsageSum } from '../../api/types';
import { dateLocale, getLocale, t } from '../../i18n';

export function duration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return t('settings.format.none');
  }
  const total = Math.round(seconds);
  if (total < 60) {
    return t('settings.format.seconds', { s: total });
  }
  if (total < 3600) {
    const m = Math.floor(total / 60);
    const s = total % 60;
    return s > 0
      ? t('settings.format.minutesSeconds', { m, s: String(s).padStart(2, '0') })
      : t('settings.format.minutes', { m });
  }
  if (total < 86_400) {
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    return m > 0
      ? t('settings.format.hoursMinutes', { h, m: String(m).padStart(2, '0') })
      : t('settings.format.hours', { h });
  }
  const d = Math.floor(total / 86_400);
  const h = Math.floor((total % 86_400) / 3600);
  return h > 0 ? t('settings.format.daysHours', { d, h }) : t('settings.format.days', { d });
}

const BYTE_UNITS = ['kilo', 'mega', 'giga'] as const;

/** A size in the largest unit that leaves it at least 1, with one decimal at most. */
export function bytes(value: number): string {
  if (!Number.isFinite(value) || value < 0) return t('settings.format.none');
  if (value < 1024) {
    // The singular: at 1 in English, at 0 and 1 in French (as DayBars says it).
    const one = getLocale() === 'fr' ? value <= 1 : value === 1;
    return t(one ? 'settings.format.byteOne' : 'settings.format.byteMany', { value });
  }
  let size = value / 1024;
  let unit = 0;
  // What rounds up to 1024 of a unit is said as 1 of the next.
  while (Math.round(size * 10) / 10 >= 1024 && unit < BYTE_UNITS.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return t(`settings.format.${BYTE_UNITS[unit]}`, {
    value: size.toLocaleString(dateLocale(), { maximumFractionDigits: 1 }),
  });
}

export function share(used: number | null | undefined): string {
  if (used === null || used === undefined || !Number.isFinite(used)) {
    return t('settings.format.unknown');
  }
  const pct = Math.round(used * 100);
  return t('settings.format.percent', { pct });
}

export function cost(sum: UsageSum): string {
  if (
    sum.cost_usd === null ||
    sum.cost_usd === undefined ||
    !Number.isFinite(sum.cost_usd) ||
    (sum.runs > 0 && sum.runs_without_cost >= sum.runs)
  ) {
    return t('settings.format.unknown');
  }
  // Under a cent, two decimals would read as nothing: a short run of a small model costs that.
  const amount = `$${sum.cost_usd.toFixed(sum.cost_usd > 0 && sum.cost_usd < 0.01 ? 4 : 2)}`;
  if (sum.runs_without_cost > 0) {
    return t('settings.format.atLeast', { amount });
  }
  return amount;
}

export function tokens(count: number): string {
  if (!Number.isFinite(count) || count < 0) {
    return t('settings.format.none');
  }
  if (count >= 1_000_000) {
    return t('settings.format.tokensM', { count: (count / 1_000_000).toFixed(1) });
  }
  if (count >= 1_000) {
    return t('settings.format.tokensK', { count: (count / 1_000).toFixed(1) });
  }
  return String(Math.round(count));
}

/** The names a harness gives its quota windows that the page says in its own language; an unknown
 * name is the harness's own word, said as it is. */
const KNOWN_WINDOWS = new Set(['five_hour', 'seven_day']);

/** A quota window's name for a reader of the page: the harness's label when it gave one, the
 * window the name stands for when the page knows it, the name itself otherwise. */
export function windowTitle(window: { name: string; label?: string | null }): string {
  if (window.label) return window.label;
  return KNOWN_WINDOWS.has(window.name) ? t(`settings.quota.window.${window.name}`) : window.name;
}
