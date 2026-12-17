import { useParams } from 'react-router';
import type { Actor } from '../api/types';
import { t } from '../i18n';

/** A stub: C38 fills a project's page. Until then every slug is « no such project ». */
// eslint-disable-next-line @typescript-eslint/no-unused-vars
export function ProjectPage(_props: { actor: Actor }) {
  const { slug } = useParams();
  return (
    <main data-page="project" className="mx-auto w-full max-w-5xl p-4">
      <h2 className="text-lg font-semibold">{slug}</h2>
      <p role="status" className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
        {t('projects.notFound')}
      </p>
    </main>
  );
}
