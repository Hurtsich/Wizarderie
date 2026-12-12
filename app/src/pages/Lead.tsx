import { Link } from 'react-router';
import { Terminal } from '../components/Terminal';
import { t } from '../i18n';
import { getShell } from '../shell';

export function Lead() {
  const shell = getShell();

  if (!shell.lead) {
    return (
      <main className="mx-auto flex w-full max-w-2xl flex-col gap-4 p-6">
        <div
          className="flex flex-col gap-3 p-5"
          style={{
            backgroundColor: 'var(--wz-surface)',
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius-lg)',
            boxShadow: 'var(--wz-shadow-sm)',
          }}
        >
          <h2 className="text-lg font-semibold" style={{ color: 'var(--wz-text)' }}>
            {t('lead.title')}
          </h2>
          <p className="text-sm leading-relaxed" style={{ color: 'var(--wz-text-muted)' }}>
            {t('lead.desktopOnly')}
          </p>
          <div>
            <Link
              to="/board"
              className="inline-block px-3 py-1.5 text-sm font-medium"
              style={{
                backgroundColor: 'var(--wz-accent)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('lead.backToBoard')}
            </Link>
          </div>
        </div>
      </main>
    );
  }

  return (
    <main className="flex min-h-0 flex-1 flex-col gap-3 p-4">
      <div className="flex items-center justify-between">
        <h2 className="text-base font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t('lead.title')}
        </h2>
      </div>
      <Terminal lead={shell.lead} />
    </main>
  );
}
