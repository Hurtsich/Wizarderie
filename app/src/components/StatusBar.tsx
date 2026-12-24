import type { CSSProperties } from 'react';
import type { Actor, DispatcherStatus } from '../api/types';
import { t } from '../i18n';
import { formatShortTime } from './CardTile';
import { StateMark, type StateShape } from './StateMark';

type Harness = DispatcherStatus['harnesses'][number];
type HarnessLook = 'suspended' | 'available' | 'failing' | 'unused';

/** Red is kept for a harness the board counts on; one that was never set up is no alarm. */
function harnessState(h: Harness): HarnessLook {
  if (h.suspension) return 'suspended';
  if (h.available) return 'available';
  return h.expected ? 'failing' : 'unused';
}

const LOOK: Record<HarnessLook, { shape: StateShape; style: CSSProperties }> = {
  suspended: { shape: 'bars', style: { backgroundColor: 'var(--wz-warning-soft)', color: 'var(--wz-warning)' } },
  available: { shape: 'check', style: { backgroundColor: 'var(--wz-surface-muted)', color: 'var(--wz-text)' } },
  failing: { shape: 'cross', style: { backgroundColor: 'var(--wz-danger-soft)', color: 'var(--wz-danger)' } },
  unused: { shape: 'square', style: { backgroundColor: 'var(--wz-surface-muted)', color: 'var(--wz-text-muted)' } },
};

function harnessWord(h: Harness) {
  if (h.available) return 'statusBar.available';
  if (h.expected) return 'statusBar.unavailable';
  switch (h.reason?.code) {
    case 'not_signed_in':
    case 'sign_in_unverified':
      return 'statusBar.notConnected';
    case 'not_installed':
      return 'statusBar.notInstalled';
    default:
      return 'statusBar.unavailable';
  }
}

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
            data-harness={h.id}
            data-state={harnessState(h)}
            className="inline-flex items-center gap-1.5 px-1.5 py-0.5"
            style={{ ...LOOK[harnessState(h)].style, borderRadius: 'var(--wz-radius-sm)' }}
          >
            <span className="font-mono">{h.id}</span>
            {h.version ? <span>{h.version}</span> : null}
            <span>
              <StateMark shape={LOOK[harnessState(h)].shape} />
              {h.suspension
                ? t('statusBar.suspendedUntil', {
                    time: formatShortTime(h.suspension.next_trial_at),
                  })
                : t(harnessWord(h))}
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
