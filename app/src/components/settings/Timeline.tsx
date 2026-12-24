import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { api } from '../../api/client';
import { queryKeys, readAgain, useEventFamilies, useProjects, useTimeline, type TimelineFilter } from '../../api/hooks';
import { follow } from '../../api/stream';
import type { BoardEvent, Project } from '../../api/types';
import { actorName, dateLocale, t } from '../../i18n';
import { eventText, familyOf, KNOWN_FAMILIES } from './eventText';

/** What the address says: the four filters, each its own parameter, so that a filtered view is a link. */
function filterFromAddress(params: URLSearchParams): TimelineFilter {
  const filter: TimelineFilter = {};
  const kind = params.get('kind');
  if (kind) filter.kind = kind;
  const card = Number(params.get('card'));
  if (params.get('card') && Number.isInteger(card) && card > 0) filter.card = card;
  const project = params.get('project');
  if (project) filter.project = project;
  const actor = params.get('actor');
  if (actor) filter.actor = actor;
  return filter;
}

/** Does an event of the stream belong in this view? The same four questions the route asks. */
export function passes(event: BoardEvent, filter: TimelineFilter, projects: Project[] | undefined): boolean {
  if (filter.kind) {
    const ok = filter.kind.endsWith('.') ? event.kind.startsWith(filter.kind) : event.kind === filter.kind;
    if (!ok) return false;
  }
  if (filter.card !== undefined && event.card_id !== filter.card) return false;
  if (filter.actor && event.actor !== filter.actor) return false;
  if (filter.project) {
    const project = projects?.find((p) => p.slug === filter.project);
    if (!project || event.project_id !== project.id) return false;
  }
  return true;
}

/** A card's number as the page writes it. */
const cardRef = (id: number): string => `#${id}`;

function when(ms: number): string {
  return new Date(ms).toLocaleString(dateLocale(), {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

const FIELD_STYLE: React.CSSProperties = {
  backgroundColor: 'var(--wz-surface)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border)',
  borderRadius: 'var(--wz-radius)',
};

export function Timeline() {
  const [params, setParams] = useSearchParams();
  const filter = useMemo(() => filterFromAddress(params), [params]);
  const filterKey = JSON.stringify(filter);
  const qc = useQueryClient();
  const { events, isLoading, isError, hasOlder, isFetchingOlder, fetchOlder } = useTimeline(filter);
  const { data: journalFamilies } = useEventFamilies();
  const projects = useProjects().data;

  // Events that came on the stream since the page opened, kept with the filter they passed.
  const [live, setLive] = useState<{ key: string; events: BoardEvent[] }>({ key: filterKey, events: [] });
  const latest = useRef({ filter, projects });
  latest.current = { filter, projects };

  useEffect(() => {
    let cancelled = false;
    let stop: (() => void) | null = null;
    const start = async () => {
      // The journal's last event is the point to follow from, as the board's own stream does.
      let after = 0;
      try {
        const last = await api<BoardEvent[]>('GET', '/api/events?tail=1');
        after = last.length > 0 ? last[last.length - 1].id : 0;
      } catch {
        // From 0: the stream itself handles the rest.
      }
      if (cancelled) return;
      // What was written after the journal was read and before the cursor, the stream will not say.
      readAgain(qc, queryKeys.timeline(latest.current.filter));
      stop = follow(after, (event) => {
        if (!passes(event, latest.current.filter, latest.current.projects)) return;
        setLive((prev) => {
          const base = prev.key === filterKey ? prev.events : [];
          return base.some((e) => e.id === event.id)
            ? prev
            : { key: filterKey, events: [event, ...base] };
        });
      });
    };
    void start();
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [filterKey, qc]);

  const shown = useMemo(() => {
    const fetched = new Set(events.map((e) => e.id));
    const fresh = live.key === filterKey ? live.events.filter((e) => !fetched.has(e.id)) : [];
    return [...fresh, ...events].sort((a, b) => b.id - a.id);
  }, [events, live, filterKey]);

  const families = useMemo(() => {
    const seen = new Set<string>(journalFamilies ?? []);
    for (const e of shown) seen.add(familyOf(e.kind));
    if (filter.kind) seen.add(familyOf(filter.kind));
    return [...seen].sort();
  }, [journalFamilies, shown, filter.kind]);

  const set = (name: string, value: string) => {
    setParams(
      (prev) => {
        const next = new URLSearchParams(prev);
        if (value) next.set(name, value);
        else next.delete(name);
        return next;
      },
      { replace: true },
    );
  };
  const filtered = params.size > 0;

  return (
    <section data-settings-tab="timeline" className="flex flex-col gap-4">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('insights.tl.title')}
      </h3>
      <div role="group" aria-label={t('insights.tl.filters')} className="flex flex-wrap items-end gap-3">
        <label className="flex flex-col gap-1 text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('insights.tl.family')}
          <select
            value={filter.kind ?? ''}
            onChange={(e) => set('kind', e.target.value)}
            className="px-2 py-1 text-sm"
            style={FIELD_STYLE}
          >
            <option value="">{t('insights.tl.allFamilies')}</option>
            {filter.kind && !filter.kind.endsWith('.') ? (
              <option value={filter.kind}>{filter.kind}</option>
            ) : null}
            {families.map((family) => (
              <option key={family} value={family}>
                {Object.hasOwn(FAMILY_LABELS, family) ? t(FAMILY_LABELS[family]) : family}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('insights.tl.card')}
          <input
            type="text"
            inputMode="numeric"
            value={params.get('card') ?? ''}
            onChange={(e) => set('card', e.target.value.replace(/\D/g, ''))}
            className="w-24 px-2 py-1 text-sm"
            style={FIELD_STYLE}
          />
        </label>
        <label className="flex flex-col gap-1 text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('insights.tl.project')}
          <select
            value={filter.project ?? ''}
            onChange={(e) => set('project', e.target.value)}
            className="px-2 py-1 text-sm"
            style={FIELD_STYLE}
          >
            <option value="">{t('insights.tl.allProjects')}</option>
            {filter.project && !projects?.some((p) => p.slug === filter.project) ? (
              <option value={filter.project}>{filter.project}</option>
            ) : null}
            {(projects ?? []).map((p) => (
              <option key={p.slug} value={p.slug}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        <label className="flex flex-col gap-1 text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('insights.tl.actor')}
          <input
            type="text"
            value={params.get('actor') ?? ''}
            onChange={(e) => set('actor', e.target.value)}
            className="w-36 px-2 py-1 text-sm"
            style={FIELD_STYLE}
          />
        </label>
        {filtered ? (
          <button
            type="button"
            onClick={() => setParams({}, { replace: true })}
            className="px-2 py-1 text-xs font-medium"
            style={FIELD_STYLE}
          >
            {t('insights.tl.clear')}
          </button>
        ) : null}
      </div>
      {isError ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {t('insights.error')}
        </p>
      ) : null}
      {!isLoading && !isError && shown.length === 0 ? (
        <p data-empty className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('insights.tl.none')}
        </p>
      ) : null}
      {shown.length > 0 ? (
        <ol
          aria-label={t('insights.tl.events')}
          data-timeline
          className="flex flex-col"
          style={{ border: '1px solid var(--wz-border)', borderRadius: 'var(--wz-radius-lg)' }}
        >
          {shown.map((e, i) => (
            <li
              key={e.id}
              data-event-id={e.id}
              data-event-kind={e.kind}
              className="flex flex-wrap items-baseline gap-x-3 gap-y-1 px-3 py-2 text-sm"
              style={{
                borderTop: i === 0 ? undefined : '1px solid var(--wz-border)',
                backgroundColor: 'var(--wz-surface)',
                color: 'var(--wz-text)',
              }}
            >
              <time
                dateTime={new Date(e.at).toISOString()}
                className="shrink-0 font-mono text-xs"
                style={{ color: 'var(--wz-text-muted)' }}
              >
                {when(e.at)}
              </time>
              <span className="shrink-0 text-xs font-medium" style={{ color: 'var(--wz-text-muted)' }}>
                {actorName(e.actor)}
              </span>
              {e.card_id !== null && e.card_id !== undefined ? (
                <Link
                  to={`/board?card=${e.card_id}`}
                  className="shrink-0 font-mono text-xs underline"
                  style={{ color: 'var(--wz-accent)' }}
                  aria-label={t('insights.tl.card.link', { card: e.card_id })}
                >
                  {cardRef(e.card_id)}
                </Link>
              ) : null}
              <span className="min-w-0 break-words">{eventText(e)}</span>
            </li>
          ))}
        </ol>
      ) : null}
      {hasOlder ? (
        <button
          type="button"
          disabled={isFetchingOlder}
          onClick={() => void fetchOlder()}
          className="self-start px-3 py-1 text-sm font-medium"
          style={FIELD_STYLE}
        >
          {t('insights.tl.older')}
        </button>
      ) : null}
    </section>
  );
}

const FAMILY_LABELS: Record<string, string> = Object.fromEntries(
  KNOWN_FAMILIES.map((family) => [family, `insights.family.${family.slice(0, -1)}`]),
);
