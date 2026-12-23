import { useEffect, useState, type CSSProperties } from 'react';
import { useConfig, useHarnessSheets, useResumeHarness } from '../../api/hooks';
import type { HarnessSheet } from '../../api/types';
import { dateLocale, t } from '../../i18n';
import { harnessText } from '../harnessText';
import { StateMark } from '../StateMark';
import { QuotaBar } from './QuotaBar';
import { duration } from './format';

const cardStyle: CSSProperties = {
  backgroundColor: 'var(--wz-surface)',
  border: '1px solid var(--wz-border)',
  borderRadius: 'var(--wz-radius-lg)',
  boxShadow: 'var(--wz-shadow-sm)',
};

const KNOWN_STEER = new Set(['none', 'stdin', 'inbox_file']);

function steerLabel(steer: string): string {
  return KNOWN_STEER.has(steer) ? t(`settings.harnesses.steer.${steer}`) : steer;
}

// The API's instants are milliseconds, as everywhere on the board; `duration` takes seconds.
function formatDateTime(epochMs: number): string {
  return new Intl.DateTimeFormat(dateLocale(), {
    dateStyle: 'short',
    timeStyle: 'short',
  }).format(new Date(epochMs));
}

function suspendedText(since: number, cause: string): string {
  return `${t('settings.harnesses.suspendedSince', { since: formatDateTime(since) })} (${cause})`;
}

function HarnessCard({
  sheet,
  isLead,
  canEdit,
  now,
  onResume,
  resuming,
  resumeError,
}: {
  sheet: HarnessSheet;
  isLead: boolean;
  canEdit: boolean;
  now: number;
  onResume: (id: string) => void;
  resuming: boolean;
  resumeError?: string;
}) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async (command: string) => {
    if (!navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(command);
      setCopied(true);
    } catch {
      // Clipboard may be unavailable in headless or restricted contexts.
    }
  };

  const stateShape = sheet.suspension ? 'bars' : sheet.available ? 'check' : 'cross';
  const stateLabel = sheet.suspension
    ? t('settings.harnesses.suspended')
    : sheet.available
      ? t('settings.harnesses.available')
      : t('settings.harnesses.unavailable');
  const stateColors = sheet.suspension
    ? { backgroundColor: 'var(--wz-warning-soft)', color: 'var(--wz-warning)' }
    : sheet.available
      ? { backgroundColor: 'var(--wz-success-soft)', color: 'var(--wz-success)' }
      : { backgroundColor: 'var(--wz-danger-soft)', color: 'var(--wz-danger)' };

  return (
    <article
      data-harness-sheet={sheet.id}
      className="flex min-w-0 flex-col gap-3 p-4"
      style={cardStyle}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <h4 className="font-mono text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
            {sheet.id}
          </h4>
          {sheet.version ? (
            <span className="font-mono text-xs" style={{ color: 'var(--wz-text-muted)' }}>
              {sheet.version}
            </span>
          ) : null}
          {isLead ? (
            <span
              data-badge="lead-harness"
              className="px-1.5 py-0.5 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-accent-soft)',
                color: 'var(--wz-accent)',
                borderRadius: 'var(--wz-radius-sm)',
              }}
            >
              {t('settings.harnesses.leadBadge')}
            </span>
          ) : null}
        </div>

        <span
          className="inline-flex items-center px-2 py-0.5 text-xs font-medium"
          style={{ ...stateColors, borderRadius: 'var(--wz-radius-sm)' }}
        >
          <StateMark shape={stateShape} />
          {stateLabel}
        </span>
      </div>

      {sheet.detail ? (
        <p className="break-words text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {harnessText(sheet.reason, sheet.detail)}
        </p>
      ) : null}

      <dl className="grid min-w-0 grid-cols-2 gap-x-4 gap-y-2 text-xs sm:grid-cols-4">
        <div className="flex flex-col gap-0.5">
          <dt style={{ color: 'var(--wz-text-muted)' }}>{t('settings.harnesses.steer')}</dt>
          <dd className="font-medium" style={{ color: 'var(--wz-text)' }}>
            {steerLabel(sheet.steer)}
          </dd>
        </div>
        <div className="flex flex-col gap-0.5">
          <dt style={{ color: 'var(--wz-text-muted)' }}>{t('settings.harnesses.resumeCap')}</dt>
          <dd className="font-medium" style={{ color: 'var(--wz-text)' }}>
            {sheet.resume ? t('settings.harnesses.yes') : t('settings.harnesses.no')}
          </dd>
        </div>
        <div className="flex flex-col gap-0.5">
          <dt style={{ color: 'var(--wz-text-muted)' }}>{t('settings.harnesses.usageCap')}</dt>
          <dd className="font-medium" style={{ color: 'var(--wz-text)' }}>
            {sheet.usage ? t('settings.harnesses.yes') : t('settings.harnesses.no')}
          </dd>
        </div>
        <div className="flex flex-col gap-0.5">
          <dt style={{ color: 'var(--wz-text-muted)' }}>{t('settings.harnesses.network')}</dt>
          <dd className="font-medium" style={{ color: 'var(--wz-text)' }}>
            {sheet.needs_network
              ? t('settings.harnesses.networkRequired')
              : t('settings.harnesses.networkNotRequired')}
          </dd>
        </div>
      </dl>

      <div className="flex flex-wrap items-center gap-2 text-xs">
        <span style={{ color: 'var(--wz-text-muted)' }}>{t('settings.harnesses.roles')}</span>
        {sheet.roles.length > 0 ? (
          <div className="flex flex-wrap items-center gap-1.5">
            {sheet.roles.map((role) => (
              <span
                key={role}
                className="px-1.5 py-0.5 font-mono"
                style={{
                  backgroundColor: 'var(--wz-surface-muted)',
                  color: 'var(--wz-text)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {role}
              </span>
            ))}
          </div>
        ) : (
          <span style={{ color: 'var(--wz-text-muted)' }}>{t('settings.harnesses.noRoles')}</span>
        )}
      </div>

      {sheet.login ? (
        <div className="flex flex-col gap-1 text-xs">
          <span style={{ color: 'var(--wz-text-muted)' }}>{t('settings.harnesses.login')}</span>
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
              {sheet.login}
            </code>
            <button
              type="button"
              onClick={() => void handleCopy(sheet.login!)}
              className="cursor-pointer px-2 py-1 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {copied ? t('settings.harnesses.copied') : t('settings.harnesses.copy')}
            </button>
          </div>
        </div>
      ) : null}

      {sheet.suspension ? (
        <div
          data-harness-suspension={sheet.id}
          className="flex flex-col gap-2 p-3 text-xs"
          style={{
            backgroundColor: 'var(--wz-warning-soft)',
            color: 'var(--wz-warning)',
            borderRadius: 'var(--wz-radius)',
          }}
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-col gap-0.5">
              <span className="font-medium">
                {suspendedText(sheet.suspension.since, sheet.suspension.cause)}
              </span>
              <span>
                {sheet.suspension.next_trial_at > now
                  ? t('settings.harnesses.nextTrial', {
                      duration: duration((sheet.suspension.next_trial_at - now) / 1000),
                    })
                  : t('settings.harnesses.nextTrialDue')}
              </span>
            </div>
            {canEdit ? (
              <button
                type="button"
                disabled={resuming}
                onClick={() => onResume(sheet.id)}
                className="cursor-pointer px-3 py-1.5 text-xs font-semibold disabled:cursor-not-allowed disabled:opacity-60"
                style={{
                  backgroundColor: 'var(--wz-accent)',
                  color: 'var(--wz-text-inverse)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                {t('settings.harnesses.resumeAction')}
              </button>
            ) : null}
          </div>
          {resumeError ? (
            <p role="alert" className="text-xs" style={{ color: 'var(--wz-danger)' }}>
              {resumeError}
            </p>
          ) : null}
        </div>
      ) : null}

      {sheet.windows.length > 0 ? (
        <div className="flex flex-col gap-2 border-t pt-2" style={{ borderColor: 'var(--wz-border)' }}>
          <span className="text-xs font-medium" style={{ color: 'var(--wz-text-muted)' }}>
            {t('settings.harnesses.quotas')}
          </span>
          <div className="flex flex-col gap-2">
            {sheet.windows.map((window) => (
              <QuotaBar key={window.name} window={window} now={now} />
            ))}
          </div>
        </div>
      ) : null}
    </article>
  );
}

export function Harnesses({ canEdit }: { canEdit: boolean }) {
  const sheets = useHarnessSheets();
  const config = useConfig();
  const resume = useResumeHarness();
  const [resumingId, setResumingId] = useState<string | null>(null);
  const [resumeErrors, setResumeErrors] = useState<Record<string, string>>({});
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    const timer = window.setInterval(() => {
      setNow(Date.now());
    }, 15_000);
    return () => window.clearInterval(timer);
  }, []);

  const leadHarness = config.data?.config.lead?.harness ?? null;

  const handleResume = async (id: string) => {
    if (!canEdit) return;
    setResumingId(id);
    setResumeErrors((prev) => {
      if (!(id in prev)) return prev;
      const next = { ...prev };
      delete next[id];
      return next;
    });
    try {
      await resume.mutateAsync(id);
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      setResumeErrors((prev) => ({ ...prev, [id]: message }));
    } finally {
      setResumingId(null);
    }
  };

  return (
    <section data-settings-tab="harnesses" className="flex min-w-0 flex-col gap-4">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.harnesses')}
      </h3>

      {sheets.isLoading ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.harnesses.loading')}
        </p>
      ) : sheets.isError ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {t('settings.harnesses.loadError', { message: sheets.error.message })}
        </p>
      ) : !sheets.data || sheets.data.length === 0 ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.harnesses.empty')}
        </p>
      ) : (
        <div className="flex min-w-0 flex-col gap-3">
          {sheets.data.map((sheet) => (
            <HarnessCard
              key={sheet.id}
              sheet={sheet}
              isLead={leadHarness === sheet.id}
              canEdit={canEdit}
              now={now}
              onResume={(id) => void handleResume(id)}
              resuming={resumingId === sheet.id}
              resumeError={resumeErrors[sheet.id]}
            />
          ))}
        </div>
      )}
    </section>
  );
}
