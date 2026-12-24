import type { QuotaWindow } from '../../api/types';
import { t } from '../../i18n';
import { StateMark } from '../StateMark';
import { duration, share, windowTitle } from './format';

const KNOWN_STATUSES = new Set(['rejected', 'rate_limited', 'limit_reached']);

function statusText(status: string): string {
  return KNOWN_STATUSES.has(status) ? t(`settings.quota.status.${status}`) : status;
}

/** `now` and the window's instants are milliseconds, as the API gives them. */
export function QuotaBar({ window, now }: { window: QuotaWindow; now: number }) {
  const title = windowTitle(window);
  const hasShare = window.used !== null && window.used !== undefined && Number.isFinite(window.used);
  const pct = hasShare ? Math.max(0, Math.min(100, Math.round((window.used as number) * 100))) : 0;
  const isRejected = Boolean(window.status && !window.status.startsWith('allowed'));
  const barColor =
    isRejected || pct >= 90
      ? 'var(--wz-danger)'
      : pct >= 70
        ? 'var(--wz-warning)'
        : 'var(--wz-info)';

  return (
    <div
      data-quota-window={window.name}
      className="flex min-w-0 flex-col gap-1 text-xs"
      style={{ color: 'var(--wz-text)' }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-medium">{title}</span>
        <div className="flex flex-wrap items-center gap-2">
          {isRejected && window.status ? (
            <span
              className="inline-flex items-center px-1.5 py-0.5 font-medium"
              style={{
                backgroundColor: 'var(--wz-danger-soft)',
                color: 'var(--wz-danger)',
                borderRadius: 'var(--wz-radius-sm)',
              }}
            >
              <StateMark shape="cross" />
              {statusText(window.status)}
            </span>
          ) : null}
          {hasShare ? <span className="font-mono font-medium">{share(window.used)}</span> : null}
        </div>
      </div>

      {hasShare ? (
        <div
          role="progressbar"
          aria-label={title}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={pct}
          className="h-2 w-full overflow-hidden"
          style={{
            backgroundColor: 'var(--wz-surface-muted)',
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          <div
            className="h-full"
            style={{
              width: `${pct}%`,
              backgroundColor: barColor,
              borderRadius: 'var(--wz-radius-sm)',
            }}
          />
        </div>
      ) : null}

      <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5" style={{ color: 'var(--wz-text-muted)' }}>
        {window.reset_at !== null && window.reset_at !== undefined ? (
          <span>
            {window.reset_at > now
              ? t('settings.quota.resetsIn', { duration: duration((window.reset_at - now) / 1000) })
              : t('settings.quota.resetDue')}
          </span>
        ) : null}
        <span>{t('settings.quota.readAgo', { duration: duration(Math.max(0, now - window.read_at) / 1000) })}</span>
      </div>
    </div>
  );
}
