import { useState } from 'react';
import { useDiagnostic } from '../../api/hooks';
import type { Check } from '../../api/types';
import { t } from '../../i18n';
import { StateMark, type StateShape } from '../StateMark';
import { checkText } from './checkText';

type CheckState = Check['state'];

const SIMPLE_CHECKS = new Set([
  'server',
  'database',
  'backup',
  'dispatcher',
  'sandbox',
  'git',
  'skills',
  'lead',
]);

function checkTitle(id: string): string {
  if (SIMPLE_CHECKS.has(id)) {
    return t(`ops.diagnostic.check.${id}`);
  }
  const colon = id.indexOf(':');
  if (colon !== -1) {
    const prefix = id.slice(0, colon);
    const name = id.slice(colon + 1);
    if (prefix === 'repo' || prefix === 'harness') {
      return t(`ops.diagnostic.check.${prefix}`, { name });
    }
    return `${prefix}: ${name}`;
  }
  return id;
}

const STATE_STYLE: Record<CheckState, { shape: StateShape; bg: string; fg: string; labelKey: string }> = {
  ok: {
    shape: 'check',
    bg: 'var(--wz-success-soft)',
    fg: 'var(--wz-success)',
    labelKey: 'ops.diagnostic.state.ok',
  },
  warning: {
    shape: 'bars',
    bg: 'var(--wz-warning-soft)',
    fg: 'var(--wz-warning)',
    labelKey: 'ops.diagnostic.state.warning',
  },
  failing: {
    shape: 'cross',
    bg: 'var(--wz-danger-soft)',
    fg: 'var(--wz-danger)',
    labelKey: 'ops.diagnostic.state.failing',
  },
};

export function DiagnosticList() {
  const diagnostic = useDiagnostic(true);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const handleCopy = async (id: string, command: string) => {
    if (!navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(command);
      setCopiedId(id);
    } catch {
      // Clipboard may be unavailable in headless or restricted contexts.
    }
  };

  const checks = diagnostic.data?.checks ?? [];
  const failingCount = checks.filter((c) => c.state === 'failing').length;
  const warningCount = checks.filter((c) => c.state === 'warning').length;
  const summaryStyle =
    failingCount > 0
      ? STATE_STYLE.failing
      : warningCount > 0
        ? STATE_STYLE.warning
        : STATE_STYLE.ok;
  const summaryText =
    failingCount > 0
      ? failingCount === 1
        ? t('ops.diagnostic.failingOne')
        : t('ops.diagnostic.failingMany', { count: failingCount })
      : warningCount > 0
        ? warningCount === 1
          ? t('ops.diagnostic.warningOne')
          : t('ops.diagnostic.warningMany', { count: warningCount })
        : t('ops.diagnostic.allOk');

  return (
    <section data-settings-tab="diagnostic" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('settings.tabs.diagnostic')}
        </h3>
        {diagnostic.data && checks.length > 0 ? (
          <span
            data-testid="diagnostic-summary"
            className="inline-flex items-center px-2 py-0.5 text-xs font-medium"
            style={{
              backgroundColor: summaryStyle.bg,
              color: summaryStyle.fg,
              borderRadius: 'var(--wz-radius-sm)',
            }}
          >
            <StateMark shape={summaryStyle.shape} />
            {summaryText}
          </span>
        ) : null}
      </div>

      {diagnostic.isLoading ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('common.loading')}
        </p>
      ) : checks.length === 0 ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('ops.diagnostic.empty')}
        </p>
      ) : (
        <ul className="flex flex-col gap-2">
          {checks.map((check) => {
            const style = STATE_STYLE[check.state];
            return (
              <li
                key={check.id}
                data-check-id={check.id}
                data-check-state={check.state}
                className="flex min-w-0 flex-col gap-1.5 py-2"
                style={{ borderBottom: '1px solid var(--wz-border)' }}
              >
                <div className="flex flex-wrap items-center gap-2">
                  <span
                    className="inline-flex items-center px-1.5 py-0.5 text-xs font-medium"
                    style={{
                      backgroundColor: style.bg,
                      color: style.fg,
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  >
                    <StateMark shape={style.shape} />
                    {t(style.labelKey)}
                  </span>
                  <span className="text-sm font-medium" style={{ color: 'var(--wz-text)' }}>
                    {checkTitle(check.id)}
                  </span>
                </div>
                {check.detail ? (
                  <p className="break-words text-sm" style={{ color: 'var(--wz-text-muted)' }}>
                    {checkText(check)}
                  </p>
                ) : null}
                {check.fix ? (
                  <div className="flex flex-wrap items-center gap-2">
                    <code
                      className="break-all px-2 py-1 font-mono text-xs"
                      style={{
                        backgroundColor: 'var(--wz-surface-muted)',
                        color: 'var(--wz-text)',
                        border: '1px solid var(--wz-border)',
                        borderRadius: 'var(--wz-radius)',
                      }}
                    >
                      {check.fix}
                    </code>
                    <button
                      type="button"
                      aria-label={t('ops.incidents.copyCommand', { command: check.fix })}
                      onClick={() => void handleCopy(check.id, check.fix!)}
                      className="cursor-pointer px-2 py-1 text-xs font-medium"
                      style={{
                        backgroundColor: 'var(--wz-surface-muted)',
                        color: 'var(--wz-text)',
                        border: '1px solid var(--wz-border)',
                        borderRadius: 'var(--wz-radius)',
                      }}
                    >
                      {copiedId === check.id ? t('ops.incidents.copied') : t('ops.incidents.copy')}
                    </button>
                  </div>
                ) : null}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
