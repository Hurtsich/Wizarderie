import { createContext, useContext, type DragEvent } from 'react';
import type { Card, Priority, Run } from '../api/types';
import { actorName, dateLocale, t } from '../i18n';
import { LiveLine } from './run/LiveLine';
import { StateMark } from './StateMark';

export interface CardTileProps {
  card: Card;
  runningRun?: Run | null;
  /** The card's entry had its run and it was stopped, nothing starts on its own again. */
  stopped?: boolean;
  pullRequestConflict?: boolean;
  onSelect: (cardId: number) => void;
  onDragStart?: (e: DragEvent<HTMLDivElement>, card: Card) => void;
  onDragEnd?: () => void;
}

/**
 * Names the project of a card, or nothing: the user's board spans every project and says which one a tile
 * belongs to when it is not the first. Any other board provides nothing.
 */
export const ProjectLabelContext = createContext<((card: Card) => string | null) | null>(null);

export function formatShortTime(timestampMs: number): string {
  const date = new Date(timestampMs);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleTimeString(dateLocale(), { hour: '2-digit', minute: '2-digit' });
}

/** Only a web address becomes a link: a card's pull request is what the forge's program printed. */
export function webAddress(address: string | null | undefined): string | null {
  return address && /^https?:\/\//i.test(address) ? address : null;
}

function priorityColors(priority: Priority): { bg: string; fg: string } {
  switch (priority) {
    case 'urgent':
      return { bg: 'var(--wz-danger-soft)', fg: 'var(--wz-danger)' };
    case 'high':
      return { bg: 'var(--wz-warning-soft)', fg: 'var(--wz-warning)' };
    case 'medium':
      return { bg: 'var(--wz-surface-muted)', fg: 'var(--wz-text-muted)' };
    case 'low':
      return { bg: 'transparent', fg: 'var(--wz-text-muted)' };
  }
}

function runActorLabel(run: Run): string {
  if (run.role && run.instance != null) return `${run.role}-${run.instance}`;
  if (run.role) return run.role;
  return t(`run.kind.${run.kind}`);
}

export function CardTile({
  card,
  runningRun,
  stopped = false,
  pullRequestConflict = false,
  onSelect,
  onDragStart,
  onDragEnd,
}: CardTileProps) {
  const prio = priorityColors(card.priority);
  const project = useContext(ProjectLabelContext)?.(card) ?? null;
  const pullRequest = webAddress(card.pull_request);
  const waits = card.status === 'done' && card.merged_at == null;

  return (
    <div
      data-card-id={card.id}
      draggable={Boolean(onDragStart)}
      onDragStart={(e) => onDragStart?.(e, card)}
      onDragEnd={() => onDragEnd?.()}
      className="flex min-w-0 flex-col gap-1.5 p-2.5 transition-colors"
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius)',
        boxShadow: 'var(--wz-shadow-sm)',
      }}
    >
      <div className="flex min-w-0 items-start justify-between gap-2">
        <button
          type="button"
          onClick={() => onSelect(card.id)}
          className="min-w-0 max-w-full cursor-pointer break-words text-left text-sm font-medium hover:underline"
          style={{ color: 'var(--wz-text)', overflowWrap: 'anywhere' }}
        >
          <span className="mr-1.5 font-mono text-xs" style={{ color: 'var(--wz-text-muted)' }}>
            {t('card.idPrefix', { id: card.id })}
          </span>
          {card.repo ? (
            <span
              data-badge="repo"
              className="mr-1.5 inline-block max-w-full px-1.5 py-0.5 align-middle text-xs font-normal"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text-muted)',
                borderRadius: 'var(--wz-radius-sm)',
                fontFamily: 'var(--wz-font-mono)',
              }}
            >
              {card.repo}
            </span>
          ) : null}
          <span>{card.title}</span>
        </button>
      </div>

      <div className="flex flex-wrap items-center gap-1.5 text-xs">
        <span
          data-badge="priority"
          className="px-1.5 py-0.5 font-medium"
          style={{
            backgroundColor: prio.bg,
            color: prio.fg,
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          {t(`priority.${card.priority}`)}
        </span>

        {card.assignee ? (
          <span
            data-badge="assignee"
            className="px-1.5 py-0.5"
            style={{
              backgroundColor: 'var(--wz-surface-muted)',
              color: 'var(--wz-text-muted)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {actorName(card.assignee)}
          </span>
        ) : null}

        {project ? (
          <span
            data-badge="project"
            className="max-w-full break-words px-1.5 py-0.5"
            style={{
              backgroundColor: 'var(--wz-surface-muted)',
              color: 'var(--wz-text-muted)',
              borderRadius: 'var(--wz-radius-sm)',
              overflowWrap: 'anywhere',
            }}
          >
            {project}
          </span>
        ) : null}

        {card.gesture_for != null ? (
          <span
            data-badge="gesture"
            title={t('card.gestureFrom', { id: card.gesture_for })}
            className="px-1.5 py-0.5 font-medium"
            style={{
              backgroundColor: 'var(--wz-accent-soft)',
              color: 'var(--wz-accent)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t('card.gesture')}
          </span>
        ) : null}

        {runningRun ? (
          <span
            data-badge="running"
            className="px-1.5 py-0.5 font-medium"
            style={{
              backgroundColor: 'var(--wz-info-soft)',
              color: 'var(--wz-info)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            <StateMark shape="circle" />
            {t('card.running', {
              who: runActorLabel(runningRun),
              since: formatShortTime(runningRun.started_at),
            })}
          </span>
        ) : stopped ? (
          <span
            data-badge="stopped"
            className="px-1.5 py-0.5 font-medium"
            style={{
              backgroundColor: 'var(--wz-warning-soft)',
              color: 'var(--wz-warning)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            <StateMark shape="square" />
            {t('card.stopped')}
          </span>
        ) : null}

        {card.frozen ? (
          <span
            data-badge="frozen"
            title={card.frozen.reason}
            className="px-1.5 py-0.5 font-medium"
            style={{
              backgroundColor: 'var(--wz-warning-soft)',
              color: 'var(--wz-warning)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            <StateMark shape="bars" />
            {t('card.frozen')}
          </span>
        ) : null}

        {card.review_state ? (
          <span
            data-badge="review-state"
            className="px-1.5 py-0.5 font-medium"
            style={{
              backgroundColor:
                card.review_state === 'approved' ? 'var(--wz-success-soft)' : 'var(--wz-warning-soft)',
              color: card.review_state === 'approved' ? 'var(--wz-success)' : 'var(--wz-warning)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            <StateMark shape={card.review_state === 'approved' ? 'check' : 'diamond'} />
            {t(`card.review.${card.review_state}`)}
          </span>
        ) : null}

        {card.proposal ? (
          <span
            data-badge="proposal"
            className="px-1.5 py-0.5"
            style={{
              backgroundColor: 'var(--wz-accent-soft)',
              color: 'var(--wz-accent)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t(`card.proposal.${card.proposal}`)}
          </span>
        ) : null}

        {card.merged_at != null ? (
          <span
            data-badge="merged"
            title={card.merged_sha ?? undefined}
            className="px-1.5 py-0.5 font-medium"
            style={{
              backgroundColor: 'var(--wz-success-soft)',
              color: 'var(--wz-success)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            <StateMark shape="check" />
            {t('card.merged')}
          </span>
        ) : null}

        {pullRequest ? (
          <a
            data-badge="pull-request"
            data-pull-request-conflict={waits && pullRequestConflict ? 'true' : undefined}
            href={pullRequest}
            target="_blank"
            rel="noreferrer noopener"
            draggable={false}
            title={pullRequest}
            className="px-1.5 py-0.5 font-medium underline"
            style={{
              backgroundColor: waits
                ? pullRequestConflict
                  ? 'var(--wz-warning-soft)'
                  : 'var(--wz-info-soft)'
                : 'var(--wz-surface-muted)',
              color: waits
                ? pullRequestConflict
                  ? 'var(--wz-warning)'
                  : 'var(--wz-info)'
                : 'var(--wz-text-muted)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t(
              waits
                ? pullRequestConflict
                  ? 'projects.pullRequest.conflict'
                  : 'projects.pullRequest.waits'
                : 'projects.pullRequest.tile',
            )}
          </a>
        ) : null}

        {card.returned_cause ? (
          <span
            data-badge="returned"
            className="max-w-full break-words px-1.5 py-0.5 font-medium"
            style={{
              backgroundColor: 'var(--wz-danger-soft)',
              color: 'var(--wz-danger)',
              borderRadius: 'var(--wz-radius-sm)',
              overflowWrap: 'anywhere',
            }}
          >
            <StateMark shape="cross" />
            {t('card.returned', { cause: t(`cause.${card.returned_cause}`) })}
          </span>
        ) : null}
      </div>

      {runningRun ? <LiveLine run={runningRun.id} kind={runningRun.kind} /> : null}

      {card.gesture_for != null ? (
        <button
          type="button"
          data-gesture-origin={card.gesture_for}
          onClick={() => onSelect(card.gesture_for as number)}
          className="cursor-pointer self-start text-left text-xs underline"
          style={{ color: 'var(--wz-accent)' }}
        >
          {t('card.gestureFrom', { id: card.gesture_for })}
        </button>
      ) : null}
    </div>
  );
}
