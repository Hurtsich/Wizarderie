import type { Actor } from '../api/types';
import { t } from '../i18n';

/** The user's board: a stub (C24 fills it). */
// eslint-disable-next-line @typescript-eslint/no-unused-vars -- the stub keeps the props its card will use
export function Mine(_props: { actor: Actor }) {
  return (
    <main data-page="mine" className="flex-1 px-4 py-3">
      <h2 className="text-lg font-semibold">{t('nav.mine')}</h2>
    </main>
  );
}
