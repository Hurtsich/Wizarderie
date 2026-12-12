import { useParams } from 'react-router';
import type { Actor } from '../api/types';
import { t } from '../i18n';

/** A request's page: a stub (C23 fills it). The id is read from the address. */
// eslint-disable-next-line @typescript-eslint/no-unused-vars -- the stub keeps the props its card will use
export function RequestPage(_props: { actor: Actor }) {
  const { id } = useParams();
  return (
    <main data-page="request" data-request={id} className="flex-1 px-4 py-3">
      <h2 className="text-lg font-semibold">{t('page.request')}</h2>
    </main>
  );
}
