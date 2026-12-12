import type { Actor } from '../api/types';
import { t } from '../i18n';

/** The home page's stub (C22 fills it). */
// eslint-disable-next-line @typescript-eslint/no-unused-vars -- the stub keeps the props its card will use
export function Home(_props: { actor: Actor }) {
  return (
    <main data-page="home" className="flex-1 px-4 py-3">
      <h2 className="text-lg font-semibold">{t('nav.home')}</h2>
    </main>
  );
}
