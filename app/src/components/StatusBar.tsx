import type { Actor, DispatcherStatus } from '../api/types';
import { t } from '../i18n';
import { formatShortTime } from './CardTile';
import { StateMark } from './StateMark';

interface StatusBarProps {
  status?: DispatcherStatus;
  actor?: Actor;
  onResumeHarness?: (id: string) => void;
  resumingId?: string | null;
}

export function StatusBar({ status, actor, onResumeHarness, resumingId }: StatusBarProps) {
  if (!status) return null;

  const isHuman = actor?.type === 'human';

  return (
    <footer
      aria-label={t('statusBar.dispatcher')}
      className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-2 text-xs"
      style={{
        backgroundColor: 'var(--wz-surface)',
        borderTop: '1px solid var(--wz-border)',
        color: 'var(--wz-text-muted)',
      }}
    >
      <div className="flex items-center gap-1.5">
        <span className="font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('statusBar.dispatcher')}
        </span>
        <span
          className="px-1.5 py-0.5 font-medium"
          style={{
            backgroundColor: status.paused ? 'var(--wz-warning-soft)' : 'var(--wz-success-soft)',
            color: status.paused ? 'var(--wz-warning)' : 'var(--wz-success)',
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          <StateMark shape={status.paused ? 'bars' : 'circle'} />
          {status.paused ? t('statusBar.paused') : t('statusBar.active')}
        </span>
        <span className="font-mono">
          {t('statusBar.runsCount', { running: status.running, max: status.max_runs })}
        </span>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <span className="font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('statusBar.harnesses')}
        </span>
        {status.harnesses.map((h) => (
          <span
            key={h.id}
            title={h.detail}
            className="inline-flex items-center gap-1.5 px-1.5 py-0.5"
            style={{
              backgroundColor: h.suspension
                ? 'var(--wz-warning-soft)'
                : h.available
                  ? 'var(--wz-surface-muted)'
                  : 'var(--wz-danger-soft)',
              color: h.suspension
                ? 'var(--wz-warning)'
                : h.available
                  ? 'var(--wz-text)'
                  : 'var(--wz-danger)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            <span className="font-mono">{h.id}</span>
            {h.version ? <span>{h.version}</span> : null}
            <span>
              <StateMark shape={h.suspension ? 'bars' : h.available ? 'check' : 'cross'} />
              {h.suspension
                ? t('statusBar.suspendedUntil', {
                    time: formatShortTime(h.suspension.next_trial_at),
                  })
                : h.available
                  ? t('statusBar.available')
                  : t('statusBar.unavailable')}
            </span>
            {h.suspension && isHuman && onResumeHarness ? (
              <button
                type="button"
                disabled={resumingId === h.id}
                onClick={() => onResumeHarness(h.id)}
                className="cursor-pointer font-medium underline"
              >
                {t('statusBar.resume')}
              </button>
            ) : null}
          </span>
        ))}
      </div>

      <div className="flex items-center gap-1.5" title={status.sandbox.detail}>
        <span className="font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('statusBar.sandbox')}
        </span>
        <span className="font-mono">{status.sandbox.backend}</span>
        <span
          className="px-1.5 py-0.5"
          style={{
            backgroundColor: status.sandbox.ok ? 'var(--wz-success-soft)' : 'var(--wz-danger-soft)',
            color: status.sandbox.ok ? 'var(--wz-success)' : 'var(--wz-danger)',
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          <StateMark shape={status.sandbox.ok ? 'check' : 'cross'} />
          {status.sandbox.ok ? t('statusBar.sandboxOk') : t('statusBar.sandboxFail')}
        </span>
      </div>

      <div className="flex items-center gap-1.5">
        <span className="font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('statusBar.lead')}
        </span>
        <span>
          {status.lead.present ? t('statusBar.leadPresent') : t('statusBar.leadAbsent')}
        </span>
        {status.lead.armed ? (
          <span
            className="px-1.5 py-0.5"
            style={{
              backgroundColor: 'var(--wz-info-soft)',
              color: 'var(--wz-info)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t('statusBar.leadWatching')}
          </span>
        ) : null}
        {status.lead.pending > 0 ? (
          <span
            className="px-1.5 py-0.5 font-medium"
            style={{
              backgroundColor: 'var(--wz-accent-soft)',
              color: 'var(--wz-accent)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            {t('statusBar.leadPending', { count: status.lead.pending })}
          </span>
        ) : null}
      </div>
    </footer>
  );
}
