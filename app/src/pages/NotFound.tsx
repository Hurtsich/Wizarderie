import { Link, useLocation } from 'react-router';
import { t } from '../i18n';

/** An address no page answers: it says so, and leads back. */
export function NotFound({ back }: { back: string }) {
  const { pathname } = useLocation();
  return (
    <main data-page="not-found" className="mx-auto flex w-full max-w-5xl flex-1 flex-col items-start gap-3 px-4 py-6">
      <h2 className="text-lg font-semibold" style={{ color: 'var(--wz-text)' }}>
        {t('notFound.title')}
      </h2>
      <p className="text-sm" style={{ color: 'var(--wz-text-muted)', overflowWrap: 'anywhere' }}>
        {t('notFound.text', { path: pathname })}
      </p>
      <Link
        to={back}
        className="px-3 py-2 text-sm font-semibold"
        style={{
          backgroundColor: 'var(--wz-accent)',
          color: 'var(--wz-text-inverse)',
          borderRadius: 'var(--wz-radius)',
        }}
      >
        {t('notFound.back')}
      </Link>
    </main>
  );
}
