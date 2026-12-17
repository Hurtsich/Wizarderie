import { Link } from 'react-router';
import type { Project, ProjectStatus } from '../../api/types';
import { t } from '../../i18n';
import { StateMark, type StateShape } from '../StateMark';

interface LaneHeaderProps {
  project: Project;
  openCount: number;
  folded: boolean;
  onToggleFold: () => void;
  onNewCard: () => void;
}

const STATUS_STYLE: Record<ProjectStatus, { bg: string; fg: string; shape: StateShape }> = {
  active: { bg: 'var(--wz-info-soft)', fg: 'var(--wz-info)', shape: 'circle' },
  scoping: { bg: 'var(--wz-warning-soft)', fg: 'var(--wz-warning)', shape: 'diamond' },
  done: { bg: 'var(--wz-success-soft)', fg: 'var(--wz-success)', shape: 'check' },
};

export function LaneHeader({
  project,
  openCount,
  folded,
  onToggleFold,
  onNewCard,
}: LaneHeaderProps) {
  const badge = STATUS_STYLE[project.status];

  return (
    <header
      data-lane-header={project.slug}
      className="flex min-w-0 flex-wrap items-center justify-between gap-2"
    >
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={onToggleFold}
          aria-expanded={!folded}
          aria-label={t(folded ? 'lanes.unfold' : 'lanes.fold', { name: project.name })}
          className="inline-flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center text-xs"
          style={{
            backgroundColor: 'var(--wz-surface-muted)',
            color: 'var(--wz-text)',
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          <svg
            aria-hidden="true"
            viewBox="0 0 16 16"
            className="h-3.5 w-3.5"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
          >
            {folded ? (
              <path d="M6 4l4 4-4 4" strokeLinecap="round" strokeLinejoin="round" />
            ) : (
              <path d="M4 6l4 4 4-4" strokeLinecap="round" strokeLinejoin="round" />
            )}
          </svg>
        </button>

        <Link
          to={`/projects/${project.slug}`}
          title={project.name}
          className="min-w-0 max-w-full truncate text-sm font-semibold hover:underline"
          style={{ color: 'var(--wz-text)' }}
        >
          {project.name}
        </Link>

        <span
          data-lane-status={project.status}
          className="inline-flex shrink-0 items-center px-1.5 py-0.5 text-xs font-medium"
          style={{
            backgroundColor: badge.bg,
            color: badge.fg,
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          <StateMark shape={badge.shape} />
          {t(`lanes.status.${project.status}`)}
        </span>

        {project.description ? (
          <span
            data-lane-description=""
            title={project.description}
            className="min-w-0 max-w-full flex-1 truncate text-xs"
            style={{ color: 'var(--wz-text-muted)' }}
          >
            {project.description}
          </span>
        ) : null}
      </div>

      <div className="flex shrink-0 items-center gap-2">
        <span
          data-lane-count=""
          className="px-1.5 py-0.5 font-mono text-xs"
          style={{
            backgroundColor: 'var(--wz-surface-muted)',
            color: 'var(--wz-text-muted)',
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          {openCount === 1 ? t('lanes.openCardsOne') : t('lanes.openCards', { count: openCount })}
        </span>

        <button
          type="button"
          data-lane-add=""
          onClick={onNewCard}
          aria-label={t('lanes.newCard', { name: project.name })}
          title={t('lanes.newCard', { name: project.name })}
          className="inline-flex h-6 w-6 cursor-pointer items-center justify-center"
          style={{
            backgroundColor: 'var(--wz-accent)',
            color: 'var(--wz-text-inverse)',
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          <svg
            aria-hidden="true"
            viewBox="0 0 16 16"
            className="h-3.5 w-3.5"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
          >
            <path d="M8 3v10M3 8h10" strokeLinecap="round" />
          </svg>
        </button>
      </div>
    </header>
  );
}
