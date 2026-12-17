import type { Actor } from '../api/types';
import { t } from '../i18n';

/** A stub: C38 fills the list of projects; the actor is what it will ask who may create one. */
// eslint-disable-next-line @typescript-eslint/no-unused-vars
export function Projects(_props: { actor: Actor }) {
  return (
    <main data-page="projects" className="mx-auto w-full max-w-5xl p-4">
      <h2 className="text-lg font-semibold">{t('nav.projects')}</h2>
    </main>
  );
}
