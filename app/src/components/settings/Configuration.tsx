import type { CSSProperties } from 'react';
import { useConfig } from '../../api/hooks';
import { t } from '../../i18n';

const cardStyle: CSSProperties = {
  backgroundColor: 'var(--wz-surface)',
  border: '1px solid var(--wz-border)',
  borderRadius: 'var(--wz-radius-lg)',
  boxShadow: 'var(--wz-shadow-sm)',
};

function envLine(k: string, v: string): string {
  return `${k}=${v}`;
}

export function Configuration() {
  const query = useConfig();
  const data = query.data;
  const cfg = data?.config;
  const mounts = cfg?.sandbox?.mount ?? [];
  const envEntries = Object.entries(cfg?.sandbox?.env ?? {}).sort(([a], [b]) => a.localeCompare(b));
  const harnessEntries = Object.entries(cfg?.harness ?? {}).sort(([a], [b]) => a.localeCompare(b));

  return (
    <section data-settings-tab="configuration" className="flex min-w-0 flex-col gap-4">
      <h3 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('settings.tabs.configuration')}
      </h3>

      {query.isLoading ? (
        <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('settings.config.loading')}
        </p>
      ) : query.isError ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {t('settings.config.loadError', { message: query.error.message })}
        </p>
      ) : data && cfg ? (
        <div className="flex min-w-0 flex-col gap-4">
          <div className="flex min-w-0 flex-col gap-1 p-4" style={cardStyle}>
            <span className="text-xs font-medium" style={{ color: 'var(--wz-text-muted)' }}>
              {t('settings.config.file')}
            </span>
            <code className="break-all font-mono text-sm" style={{ color: 'var(--wz-text)' }}>
              {data.path}
            </code>
            <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
              {t('settings.config.restartHint')}
            </p>
          </div>

          {data.changed ? (
            <p role="alert" className="p-4 text-sm font-medium" style={{ ...cardStyle, color: 'var(--wz-danger)' }}>
              {data.error
                ? t('settings.config.unreadable', { message: data.error })
                : t('settings.config.changed')}
            </p>
          ) : null}

          <div className="grid min-w-0 grid-cols-1 gap-4 sm:grid-cols-2">
            <section className="flex min-w-0 flex-col gap-2 p-4" style={cardStyle}>
              <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
                {t('settings.config.server')}
              </h4>
              <dl className="flex flex-col gap-1 text-sm">
                <div className="flex items-baseline justify-between gap-2">
                  <dt className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                    {t('settings.config.port')}
                  </dt>
                  <dd className="font-mono font-medium" style={{ color: 'var(--wz-text)' }}>
                    {cfg.server?.port ?? t('settings.config.defaultValue')}
                  </dd>
                </div>
              </dl>
            </section>

            <section className="flex min-w-0 flex-col gap-2 p-4" style={cardStyle}>
              <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
                {t('settings.config.lead')}
              </h4>
              <dl className="flex flex-col gap-1 text-sm">
                <div className="flex items-baseline justify-between gap-2">
                  <dt className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                    {t('settings.config.leadHarness')}
                  </dt>
                  <dd className="font-mono font-medium" style={{ color: 'var(--wz-text)' }}>
                    {cfg.lead?.harness ?? t('settings.config.defaultValue')}
                  </dd>
                </div>
              </dl>
            </section>
          </div>

          <section className="flex min-w-0 flex-col gap-3 p-4" style={cardStyle}>
            <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
              {t('settings.config.sandbox')}
            </h4>

            <div className="flex flex-col gap-1 text-xs">
              <span className="font-medium" style={{ color: 'var(--wz-text-muted)' }}>
                {t('settings.config.mounts')}
              </span>
              {mounts.length === 0 ? (
                <span style={{ color: 'var(--wz-text-muted)' }}>{t('settings.config.empty')}</span>
              ) : (
                <ul className="flex flex-col gap-1">
                  {mounts.map((m) => (
                    <li
                      key={`${m.path}:${m.access}`}
                      className="flex flex-wrap items-center justify-between gap-2 px-2 py-1 font-mono"
                      style={{
                        backgroundColor: 'var(--wz-surface-muted)',
                        color: 'var(--wz-text)',
                        borderRadius: 'var(--wz-radius-sm)',
                      }}
                    >
                      <span className="break-all">{m.path}</span>
                      <span style={{ color: 'var(--wz-text-muted)' }}>{m.access}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>

            <div className="flex flex-col gap-1 text-xs">
              <span className="font-medium" style={{ color: 'var(--wz-text-muted)' }}>
                {t('settings.config.env')}
              </span>
              {envEntries.length === 0 ? (
                <span style={{ color: 'var(--wz-text-muted)' }}>{t('settings.config.empty')}</span>
              ) : (
                <ul className="flex flex-col gap-1">
                  {envEntries.map(([k, v]) => (
                    <li
                      key={k}
                      className="break-all px-2 py-1 font-mono"
                      style={{
                        backgroundColor: 'var(--wz-surface-muted)',
                        color: 'var(--wz-text)',
                        borderRadius: 'var(--wz-radius-sm)',
                      }}
                    >
                      {envLine(k, v)}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </section>

          <section className="flex min-w-0 flex-col gap-3 p-4" style={cardStyle}>
            <h4 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
              {t('settings.config.harnesses')}
            </h4>
            {harnessEntries.length === 0 ? (
              <span className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                {t('settings.config.empty')}
              </span>
            ) : (
              <div className="flex flex-col gap-2">
                {harnessEntries.map(([id, h]) => (
                  <div
                    key={id}
                    className="flex flex-col gap-1 p-2.5 text-xs"
                    style={{
                      backgroundColor: 'var(--wz-surface-muted)',
                      borderRadius: 'var(--wz-radius)',
                    }}
                  >
                    <span className="font-mono font-semibold" style={{ color: 'var(--wz-text)' }}>
                      {id}
                    </span>
                    <div className="flex flex-wrap gap-x-4 gap-y-1">
                      <span className="inline-flex items-baseline gap-1">
                        <span style={{ color: 'var(--wz-text-muted)' }}>{t('settings.config.program')}</span>
                        <code className="break-all font-mono" style={{ color: 'var(--wz-text)' }}>
                          {h.program ?? t('settings.config.defaultValue')}
                        </code>
                      </span>
                      <span className="inline-flex items-baseline gap-1">
                        <span style={{ color: 'var(--wz-text-muted)' }}>{t('settings.config.auth')}</span>
                        <code className="break-all font-mono" style={{ color: 'var(--wz-text)' }}>
                          {h.auth ?? t('settings.config.defaultValue')}
                        </code>
                      </span>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>
      ) : null}
    </section>
  );
}
