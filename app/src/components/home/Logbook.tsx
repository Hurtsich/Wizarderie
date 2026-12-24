import { useState } from 'react';
import { Link } from 'react-router';
import { useLogbook } from '../../api/hooks';
import type { Mark } from '../../api/types';
import { actorName, dateLocale, t } from '../../i18n';
import { blockStyle } from './block';
import { place, rows, type Bar } from './frieze';

const WINDOWS = [12, 24, 72] as const;
type Hours = (typeof WINDOWS)[number];
export const STORAGE_KEY = 'wzdr.logbook';

function storedHours(): Hours {
  try {
    const value = Number(window.localStorage.getItem(STORAGE_KEY));
    return (WINDOWS as readonly number[]).includes(value) ? (value as Hours) : 24;
  } catch {
    return 24;
  }
}

function when(ms: number): string {
  return new Date(ms).toLocaleString(dateLocale(), {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

const KIND_COLOUR: Record<Bar['kind'], string> = {
  work: 'var(--wz-accent)',
  review: 'var(--wz-info)',
  merge: 'var(--wz-neutral)',
};

function barStyle(bar: Bar): React.CSSProperties {
  const style: React.CSSProperties = {
    left: `${bar.left * 100}%`,
    width: `${bar.width * 100}%`,
    minWidth: '0.5rem',
    backgroundColor: bar.state === 'failed' ? 'var(--wz-danger)' : KIND_COLOUR[bar.kind],
    color: 'var(--wz-text-inverse)',
    borderRadius: 'var(--wz-radius-sm)',
  };
  if (bar.state === 'stopped') {
    style.backgroundImage =
      'repeating-linear-gradient(45deg, transparent 0 4px, var(--wz-surface) 4px 6px)';
  }
  return style;
}

export function Logbook() {
  const [hours, setHours] = useState<Hours>(storedHours);
  const { data } = useLogbook(hours);
  // A reply that is no logbook (a server in between two versions) draws nothing rather than crash.
  const logbook = data && Array.isArray(data.spans) && Array.isArray(data.marks) ? data : undefined;

  const choose = (h: Hours) => {
    setHours(h);
    try {
      window.localStorage.setItem(STORAGE_KEY, String(h));
    } catch {
      // No storage: the choice lasts as long as the page.
    }
  };

  const list = logbook ? rows(logbook, logbook.to) : [];
  const quiet = list.length === 0 && !logbook?.marks.length;
  const text = (bar: Bar, who: string) => {
    if (!logbook) return '';
    const span = logbook.spans.find((s) => s.run === bar.run);
    const state = t(`home.logbook.state.${bar.state}`);
    const kind = t(`home.sessions.kind.${bar.kind}`);
    if (!span || span.end == null)
      return t('home.logbook.barOpen', {
        who,
        card: bar.card,
        kind,
        from: when(span?.start ?? logbook.from),
        state,
      });
    return t('home.logbook.bar', {
      who,
      card: bar.card,
      kind,
      from: when(span.start),
      to: when(span.end),
      state,
    });
  };
  const markText = (m: Mark) =>
    t('home.logbook.markText', {
      what: t(`home.logbook.mark.${m.kind}`),
      actor: actorName(m.actor),
      card: m.card ?? '–',
      at: when(m.at),
    });

  return (
    <section
      data-block="logbook"
      data-quiet={quiet}
      aria-label={t('home.logbook')}
      className="flex flex-col gap-2 p-3"
      style={blockStyle(quiet)}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
          {t('home.logbook')}
        </h3>
        <div role="group" aria-label={t('home.logbook.windows')} className="flex gap-1">
          {WINDOWS.map((h) => (
            <button
              key={h}
              type="button"
              aria-pressed={hours === h}
              onClick={() => choose(h)}
              className="px-2 py-1 text-xs font-medium"
              style={{
                borderRadius: 'var(--wz-radius)',
                border: '1px solid var(--wz-border)',
                backgroundColor: hours === h ? 'var(--wz-accent)' : 'var(--wz-surface)',
                color: hours === h ? 'var(--wz-text-inverse)' : 'var(--wz-text)',
              }}
            >
              {t('home.logbook.hours', { hours: h })}
            </button>
          ))}
        </div>
      </div>
      {logbook?.truncated ? (
        <p role="note" className="text-xs" style={{ color: 'var(--wz-warning)' }}>
          {t('home.logbook.truncated')}
        </p>
      ) : null}
      {logbook && list.length === 0 ? (
        <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('home.logbook.none')}
        </p>
      ) : null}
      {logbook && (list.length > 0 || logbook.marks.length > 0) ? (
        <div
          tabIndex={0}
          role="group"
          aria-label={t('home.logbook.frame')}
          data-logbook-frame
          className="overflow-x-auto"
        >
          {/* On a phone the rows take the width there is: the newest runs, at the right end, stay in sight. */}
          <div className="flex flex-col gap-1 sm:min-w-[40rem]">
            {logbook.marks.length > 0 ? (
              <div className="flex items-center gap-2">
                <span className="w-24 shrink-0 text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                  {t('home.logbook.marks')}
                </span>
                <ul className="relative mx-2 h-5 flex-1">
                  {logbook.marks.map((m, i) => {
                    const style: React.CSSProperties = {
                      left: `${place(m.at, logbook) * 100}%`,
                      transform: 'translateX(-50%)',
                      color: 'var(--wz-text)',
                    };
                    const glyph = (
                      <>
                        <span aria-hidden="true">{t('home.markGlyph')}</span>
                        <span className="sr-only">{markText(m)}</span>
                      </>
                    );
                    return (
                      <li
                        key={`${m.kind}-${m.at}-${i}`}
                        className="absolute text-xs"
                        style={style}
                        title={markText(m)}
                      >
                        {m.card != null ? (
                          <Link to={`/board?card=${m.card}`}>{glyph}</Link>
                        ) : (
                          <span tabIndex={0}>{glyph}</span>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </div>
            ) : null}
            {list.map((row) => (
              <div key={row.who} className="flex items-center gap-2" data-row={row.who}>
                <span
                  className="w-24 shrink-0 truncate font-mono text-xs"
                  title={row.who}
                  style={{ color: 'var(--wz-text)' }}
                >
                  {row.who}
                </span>
                <ul
                  className="relative mx-2 h-5 flex-1"
                  style={{
                    backgroundColor: 'var(--wz-surface-muted)',
                    borderRadius: 'var(--wz-radius-sm)',
                  }}
                >
                  {row.bars.map((bar) => (
                    <li
                      key={bar.run}
                      className="absolute inset-y-0"
                      style={barStyle(bar)}
                      data-bar-state={bar.state}
                      title={text(bar, row.who)}
                    >
                      <Link
                        to={`/board?card=${bar.card}`}
                        className="flex h-full items-center justify-center text-xs font-bold"
                        aria-label={text(bar, row.who)}
                      >
                        <span aria-hidden="true">
                          {bar.state === 'failed' ? t('home.failedGlyph') : ''}
                        </span>
                        <span className="sr-only">{t(`home.logbook.state.${bar.state}`)}</span>
                      </Link>
                    </li>
                  ))}
                </ul>
              </div>
            ))}
            <div
              className="flex justify-between pl-26 text-xs"
              style={{ color: 'var(--wz-text-muted)' }}
            >
              <span>{when(logbook.from)}</span>
              <span>{when(logbook.to)}</span>
            </div>
          </div>
        </div>
      ) : null}
    </section>
  );
}
