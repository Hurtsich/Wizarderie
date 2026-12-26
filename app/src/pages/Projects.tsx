import { useMemo, useState, type CSSProperties, type FormEvent } from 'react';
import { Link, useNavigate } from 'react-router';
import { useAllCards, useCreateProject, useProjects } from '../api/hooks';
import type { Actor, Card, Project, Status } from '../api/types';
import { slugOf, statusLabel } from '../components/project/ProjectHeader';
import { t } from '../i18n';

const COLUMNS: Status[] = ['backlog', 'todo', 'in_progress', 'review', 'done'];
const muted = { color: 'var(--wz-text-muted)' } as const;
const control: CSSProperties = {
  backgroundColor: 'var(--wz-surface)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border-strong)',
  borderRadius: 'var(--wz-radius-sm)',
  maxWidth: '100%',
};

/** A project's cards by column: the ones the page already holds, archived cards left out. */
function countsOf(cards: Card[], project: Project): Record<Status, number> {
  const counts: Record<Status, number> = { backlog: 0, todo: 0, in_progress: 0, review: 0, done: 0 };
  for (const card of cards) {
    if (card.project_id === project.id && card.archived_at == null) counts[card.status] += 1;
  }
  return counts;
}

function Tile({ project, counts }: { project: Project; counts: Record<Status, number> | null }) {
  return (
    <li
      data-project={project.slug}
      className="flex min-w-0 flex-col gap-2 p-3"
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius)',
        boxShadow: 'var(--wz-shadow-sm)',
      }}
    >
      <div className="flex min-w-0 flex-wrap items-baseline justify-between gap-2">
        <Link
          to={`/projects/${encodeURIComponent(project.slug)}`}
          className="min-w-0 text-sm font-semibold underline-offset-2 hover:underline"
          style={{ color: 'var(--wz-accent)', overflowWrap: 'anywhere' }}
        >
          {project.name}
        </Link>
        <span
          data-badge="status"
          className="px-1.5 text-xs"
          style={{
            backgroundColor: project.status === 'active' ? 'var(--wz-accent-soft)' : 'var(--wz-neutral-soft)',
            color: project.status === 'active' ? 'var(--wz-accent)' : 'var(--wz-neutral)',
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          {statusLabel(project.status)}
        </span>
      </div>
      {project.description ? (
        <p className="text-sm" style={{ overflowWrap: 'anywhere' }}>
          {project.description}
        </p>
      ) : null}
      {project.builds_on.length > 0 ? (
        <p className="text-xs" style={muted} data-builds-on>
          {t('projects.tile.buildsOn', { slugs: project.builds_on.join(', ') })}
        </p>
      ) : null}
      {counts ? (
        <dl className="grid grid-cols-5 gap-1 text-center text-xs" data-counts>
          {COLUMNS.map((column) => (
            <div key={column} data-count={column} className="min-w-0">
              <dd className="text-sm font-semibold" style={counts[column] === 0 ? muted : undefined}>
                {counts[column]}
              </dd>
              <dt style={{ ...muted, overflowWrap: 'anywhere', lineHeight: 1.2 }}>
                {t(`status.${column}`)}
              </dt>
            </div>
          ))}
        </dl>
      ) : null}
    </li>
  );
}

/** The form that creates a project: a name and the path of a repository. Drawn for the user alone. */
function CreateForm() {
  const create = useCreateProject();
  const navigate = useNavigate();
  const [name, setName] = useState('');
  const [repo, setRepo] = useState('');
  const [error, setError] = useState<string | null>(null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim() || !repo.trim() || create.isPending) return;
    setError(null);
    try {
      const made = await create.mutateAsync({ slug: slugOf(name), name: name.trim(), repo: repo.trim() });
      setName('');
      setRepo('');
      void navigate(`/projects/${encodeURIComponent(made.slug)}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };
  const aboutName = error !== null && /slug|name|nom court/i.test(error) && !/repository/i.test(error);

  return (
    <form
      onSubmit={submit}
      data-form="create-project"
      aria-label={t('projects.create.title')}
      className="flex min-w-0 flex-col gap-3 p-3"
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius-lg)',
      }}
    >
      <h3 className="text-base font-semibold">{t('projects.create.title')}</h3>
      <label className="flex min-w-0 flex-col gap-1 text-sm">
        <span>{t('projects.create.name')}</span>
        <input
          type="text"
          value={name}
          className="w-full px-2 py-1 text-sm"
          style={control}
          onChange={(e) => setName(e.target.value)}
        />
      </label>
      {aboutName ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {error}
        </p>
      ) : null}
      <label className="flex min-w-0 flex-col gap-1 text-sm">
        <span>{t('projects.create.repo')}</span>
        <input
          type="text"
          value={repo}
          placeholder={t('projects.create.repoPlaceholder')}
          className="w-full px-2 py-1 text-sm"
          style={{ ...control, fontFamily: 'var(--wz-font-mono)' }}
          onChange={(e) => setRepo(e.target.value)}
        />
      </label>
      {error !== null && !aboutName ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {error}
        </p>
      ) : null}
      <div>
        <button
          type="submit"
          className="px-3 py-1 text-sm disabled:opacity-50"
          style={{
            backgroundColor: 'var(--wz-accent)',
            color: 'var(--wz-text-inverse)',
            borderRadius: 'var(--wz-radius)',
          }}
          disabled={!name.trim() || !repo.trim() || create.isPending}
        >
          {t('projects.create.submit')}
        </button>
      </div>
    </form>
  );
}

/** The projects: a tile each, the archived ones apart and folded, and a form to create one for the user. */
export function Projects({ actor }: { actor: Actor }) {
  const projects = useProjects();
  const cards = useAllCards();
  const sorted = useMemo(
    () => [...(projects.data ?? [])].sort((a, b) => a.name.localeCompare(b.name)),
    [projects.data],
  );
  const live = sorted.filter((p) => p.archived_at == null);
  const archived = sorted.filter((p) => p.archived_at != null);

  return (
    <main data-page="projects" className="mx-auto flex w-full max-w-5xl min-w-0 flex-col gap-4 p-4">
      <h2 className="text-lg font-semibold">{t('nav.projects')}</h2>
      {projects.error ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {t('projects.loadError', { message: (projects.error as Error).message })}
        </p>
      ) : null}
      {projects.isLoading ? (
        <p role="status" className="text-sm" style={muted}>
          {t('projects.loading')}
        </p>
      ) : null}
      {projects.data && live.length === 0 ? (
        <p className="text-sm" style={muted}>
          {t('projects.none')}
        </p>
      ) : null}
      {live.length > 0 ? (
        <ul className="grid min-w-0 grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-3" data-list="projects">
          {live.map((project) => (
            <Tile
              key={project.id}
              project={project}
              counts={cards.data ? countsOf(cards.data, project) : null}
            />
          ))}
        </ul>
      ) : null}
      {archived.length > 0 ? (
        <details data-list="archived" className="min-w-0">
          <summary className="cursor-pointer text-sm font-medium" style={muted}>
            {t('projects.archivedList', { count: archived.length })}
          </summary>
          <ul className="mt-2 grid min-w-0 grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-3">
            {archived.map((project) => (
              <Tile key={project.id} project={project} counts={null} />
            ))}
          </ul>
        </details>
      ) : null}
      {actor.type === 'human' ? <CreateForm /> : null}
    </main>
  );
}
