import { useState } from 'react';
import { Link } from 'react-router';
import { useCards, useCreateCard, useProjects, useRoles } from '../../api/hooks';
import type { Actor } from '../../api/types';
import { t } from '../../i18n';
import { NewCardDialog } from '../NewCardDialog';

const ACTION = 'cursor-pointer self-start px-3 py-2 text-sm font-semibold';
const PRIMARY = {
  backgroundColor: 'var(--wz-accent)',
  color: 'var(--wz-text-inverse)',
  borderRadius: 'var(--wz-radius)',
} as const;

/** On a board that holds no card yet, the one gesture that starts it. */
export function FirstCard({ actor }: { actor: Actor }) {
  const cards = useCards();
  const projects = useProjects();
  const empty = cards.data?.length === 0;
  const roles = useRoles(empty).data ?? [];
  const create = useCreateCard();
  const [open, setOpen] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);

  if (!empty || !projects.data) return null;
  const live = projects.data.filter((p) => !p.archived_at);
  const only = live.length === 1 ? live[0] : null;

  return (
    <section data-first-card className="flex flex-col gap-2">
      <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
        {t('home.first.text')}
      </p>
      {only ? (
        <button type="button" className={ACTION} style={PRIMARY} onClick={() => setOpen(true)}>
          {t('home.first.card')}
        </button>
      ) : (
        <Link to={live.length === 0 ? '/projects' : '/board'} className={ACTION} style={PRIMARY}>
          {t(live.length === 0 ? 'home.first.project' : 'home.first.board')}
        </Link>
      )}
      {failed ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {failed}
        </p>
      ) : null}
      <NewCardDialog
        open={open && only !== null}
        projectSlug={only?.slug ?? ''}
        projectName={only?.name}
        projectRepo={only?.repo}
        actor={actor}
        roles={roles}
        onClose={() => setOpen(false)}
        onCreate={async (body) => {
          setFailed(null);
          try {
            await create.mutateAsync(body);
          } catch (err) {
            setFailed(err instanceof Error ? err.message : String(err));
            throw err;
          }
        }}
      />
    </section>
  );
}
