import { useState } from 'react';
import { Link } from 'react-router';
import { useIncidents, useRelaunchCard, useResumeHarness, useCardRuns } from '../../api/hooks';
import type { Incident, Incidents as IncidentsData, Run } from '../../api/types';
import { t } from '../../i18n';
import { StateMark } from '../StateMark';
import { duration } from './format';
import { causeText, incidentText } from './incidentText';

type RunBrief = IncidentsData['recent'][number];

/** Gravest first: sandbox, harness, limit, project, card. */
const GRAVITY: Record<Incident['kind'], number> = {
  sandbox_unavailable: 0,
  harness_unavailable: 1,
  harness_suspended: 2,
  limit_reached: 3,
  project_not_ready: 4,
  rework_cap: 5,
  run_failed: 6,
};

function sortByGravity(incidents: readonly Incident[]): Incident[] {
  return [...incidents].sort((a, b) => (GRAVITY[a.kind] ?? 99) - (GRAVITY[b.kind] ?? 99));
}

function isWarningKind(kind: Incident['kind']): boolean {
  return kind === 'limit_reached' || kind === 'harness_suspended';
}

function hasRanAgain(
  run: RunBrief,
  recent: readonly RunBrief[],
  open: readonly Incident[],
  cardRuns?: readonly Run[],
): boolean {
  const newerRecent = recent.some(
    (other) =>
      other.card === run.card &&
      other.id !== run.id &&
      (other.started_at > run.started_at || (other.started_at === run.started_at && other.id > run.id)),
  );
  if (newerRecent) return true;
  if (open.some((inc) => inc.card === run.card && inc.run != null && inc.run > run.id)) {
    return true;
  }
  return (
    cardRuns?.some(
      (other) =>
        other.id !== run.id &&
        (other.started_at > run.started_at || (other.started_at === run.started_at && other.id > run.id)),
    ) ?? false
  );
}

function RecentRunRow({
  run,
  recent,
  open,
  nowMs,
}: {
  run: RunBrief;
  recent: readonly RunBrief[];
  open: readonly Incident[];
  nowMs: number;
}) {
  const cardRuns = useCardRuns(run.card);
  const ranAgain = hasRanAgain(run, recent, open, cardRuns.data);
  const when = ageLabel(run.ended_at ?? run.started_at, nowMs);
  const cause = run.cause ? causeText(run.cause) : '';
  return (
    <li
      data-recent-run={run.id}
      className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-sm"
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius)',
      }}
    >
      <div className="flex flex-wrap items-center gap-2">
        <Link
          to={`/board?card=${run.card}`}
          className="font-mono text-xs font-medium underline"
          style={{ color: 'var(--wz-accent)' }}
        >
          {t('ops.incidents.cardLink', { id: run.card })}
        </Link>
        {cause ? <span style={{ color: 'var(--wz-text)' }}>{cause}</span> : null}
        {ranAgain ? (
          <span
            data-ran-again="true"
            className="px-1.5 py-0.5 text-xs font-medium"
            style={{
              backgroundColor: 'var(--wz-neutral-soft)',
              color: 'var(--wz-neutral)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t('ops.incidents.ranAgain')}
          </span>
        ) : null}
      </div>
      {when ? (
        <span className="font-mono text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {when}
        </span>
      ) : null}
    </li>
  );
}

function ageLabel(timestampMs: number | null | undefined, nowMs: number): string | null {
  if (timestampMs == null) return null;
  const secs = Math.max(0, Math.floor((nowMs - timestampMs) / 1000));
  return t('ops.incidents.ago', { duration: duration(secs) });
}

export function Incidents({ canEdit }: { canEdit: boolean }) {
  const incidents = useIncidents(true);
  const relaunchCard = useRelaunchCard();
  const resumeHarness = useResumeHarness();
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [nowMs] = useState(() => Date.now());

  const handleCopy = async (key: string, command: string) => {
    if (!navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(command);
      setCopiedKey(key);
    } catch {
      // Clipboard may be unavailable in headless or restricted contexts.
    }
  };

  const open = incidents.data ? sortByGravity(incidents.data.open) : [];
  const recent = incidents.data?.recent ?? [];

  return (
    <section data-settings-tab="incidents" className="flex flex-col gap-6">
      <div className="flex flex-col gap-3">
        <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('ops.incidents.openHeading')}
        </h3>

        {incidents.isLoading ? (
          <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
            {t('common.loading')}
          </p>
        ) : open.length === 0 ? (
          <p data-testid="incidents-empty" className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
            {t('ops.incidents.none')}
          </p>
        ) : (
          <ul className="flex flex-col gap-2.5">
            {open.map((incident, idx) => {
              const copyId = `inc-${idx}-${incident.kind}-${incident.card ?? incident.harness ?? ''}`;
              const info = incidentText(incident);
              const warn = isWarningKind(incident.kind);
              const sinceAge = ageLabel(incident.since, nowMs);
              const canRelaunch =
                canEdit &&
                (incident.kind === 'run_failed' || incident.kind === 'rework_cap') &&
                incident.card != null;
              const canResume =
                canEdit &&
                (incident.kind === 'harness_suspended' ||
                  (incident.kind === 'limit_reached' && incident.cause != null)) &&
                incident.harness != null;

              return (
                <li
                  key={copyId}
                  data-incident-kind={incident.kind}
                  className="flex min-w-0 flex-col gap-2 p-3"
                  style={{
                    backgroundColor: 'var(--wz-surface)',
                    border: '1px solid var(--wz-border)',
                    borderRadius: 'var(--wz-radius)',
                    boxShadow: 'var(--wz-shadow-sm)',
                  }}
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2">
                      <span
                        className="inline-flex items-center px-1.5 py-0.5 text-xs font-medium"
                        style={{
                          backgroundColor: warn ? 'var(--wz-warning-soft)' : 'var(--wz-danger-soft)',
                          color: warn ? 'var(--wz-warning)' : 'var(--wz-danger)',
                          borderRadius: 'var(--wz-radius-sm)',
                        }}
                      >
                        <StateMark shape={warn ? 'bars' : 'cross'} />
                        {t(warn ? 'ops.incidents.state.warning' : 'ops.incidents.state.danger')}
                      </span>
                      <span className="text-sm font-semibold" style={{ color: 'var(--wz-text)' }}>
                        {info.title}
                      </span>
                      {incident.card != null ? (
                        <Link
                          to={`/board?card=${incident.card}`}
                          className="font-mono text-xs font-medium underline"
                          style={{ color: 'var(--wz-accent)' }}
                        >
                          {t('ops.incidents.cardLink', { id: incident.card })}
                        </Link>
                      ) : null}
                    </div>
                    {sinceAge ? (
                      <span className="font-mono text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                        {sinceAge}
                      </span>
                    ) : null}
                  </div>

                  {info.detail ? (
                    <p className="break-words text-sm" style={{ color: 'var(--wz-text-muted)' }}>
                      {info.detail}
                    </p>
                  ) : null}

                  {info.fix || canRelaunch || canResume ? (
                    <div className="flex flex-wrap items-center gap-2 pt-0.5">
                      {info.fix ? (
                        <>
                          <code
                            className="break-all px-2 py-1 font-mono text-xs"
                            style={{
                              backgroundColor: 'var(--wz-surface-muted)',
                              color: 'var(--wz-text)',
                              border: '1px solid var(--wz-border)',
                              borderRadius: 'var(--wz-radius)',
                            }}
                          >
                            {info.fix}
                          </code>
                          <button
                            type="button"
                            aria-label={t('ops.incidents.copyCommand', { command: info.fix })}
                            onClick={() => void handleCopy(copyId, info.fix!)}
                            className="cursor-pointer px-2 py-1 text-xs font-medium"
                            style={{
                              backgroundColor: 'var(--wz-surface-muted)',
                              color: 'var(--wz-text)',
                              border: '1px solid var(--wz-border)',
                              borderRadius: 'var(--wz-radius)',
                            }}
                          >
                            {copiedKey === copyId ? t('ops.incidents.copied') : t('ops.incidents.copy')}
                          </button>
                        </>
                      ) : null}
                      {canRelaunch && incident.card != null ? (
                        <button
                          type="button"
                          disabled={relaunchCard.isPending}
                          onClick={() => relaunchCard.mutate(incident.card!)}
                          className="cursor-pointer px-2.5 py-1 text-xs font-semibold"
                          style={{
                            backgroundColor: 'var(--wz-accent)',
                            color: 'var(--wz-text-inverse)',
                            borderRadius: 'var(--wz-radius)',
                          }}
                        >
                          {relaunchCard.isPending
                            ? t('ops.incidents.relaunching')
                            : t('ops.incidents.relaunch')}
                        </button>
                      ) : null}
                      {canResume && incident.harness != null ? (
                        <button
                          type="button"
                          disabled={resumeHarness.isPending}
                          onClick={() => resumeHarness.mutate(incident.harness!)}
                          className="cursor-pointer px-2.5 py-1 text-xs font-semibold"
                          style={{
                            backgroundColor: 'var(--wz-accent)',
                            color: 'var(--wz-text-inverse)',
                            borderRadius: 'var(--wz-radius)',
                          }}
                        >
                          {resumeHarness.isPending
                            ? t('ops.incidents.resuming')
                            : t('ops.incidents.resume')}
                        </button>
                      ) : null}
                    </div>
                  ) : null}
                </li>
              );
            })}
          </ul>
        )}
      </div>

      <div className="flex flex-col gap-3">
        <h4 className="text-sm font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('ops.incidents.lately')}
        </h4>
        {recent.length === 0 ? (
          <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
            {t('ops.incidents.latelyNone')}
          </p>
        ) : (
          <ul className="flex flex-col gap-1.5">
            {recent.map((run) => (
              <RecentRunRow key={run.id} run={run} recent={recent} open={open} nowMs={nowMs} />
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
