import { useParams } from 'react-router';
import { useProject, useProjects, useSpec } from '../api/hooks';
import type { Actor } from '../api/types';
import { ProjectHeader } from '../components/project/ProjectHeader';
import { SpecEditor } from '../components/project/SpecEditor';
import { SpecHistory } from '../components/project/SpecHistory';
import { t } from '../i18n';

/** A project's page: its header, its specification and the history of the specification. */
export function ProjectPage({ actor }: { actor: Actor }) {
  const { slug = '' } = useParams();
  const project = useProject(slug);
  const projects = useProjects();
  const spec = useSpec(slug);

  if (project.error || (project.data === undefined && !project.isLoading)) {
    return (
      <main data-page="project" className="mx-auto w-full max-w-5xl p-4">
        <h2 className="text-lg font-semibold">{slug}</h2>
        <p role="status" className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('projects.notFound')}
        </p>
      </main>
    );
  }
  if (project.data === undefined) {
    return (
      <main data-page="project" className="mx-auto w-full max-w-5xl p-4">
        <h2 className="text-lg font-semibold">{slug}</h2>
        <p role="status" className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('projects.loading')}
        </p>
      </main>
    );
  }

  const archived = project.data.archived_at != null;
  // The user and the lead write the specification; an agent reads it.
  const canEdit = (actor.type === 'human' || actor.type === 'lead') && !archived;

  return (
    <main data-page="project" className="mx-auto flex w-full max-w-5xl min-w-0 flex-col gap-6 p-4">
      <ProjectHeader project={project.data} actor={actor} projects={projects.data ?? []} />
      {spec.data ? (
        <SpecEditor
          slug={slug}
          spec={spec.data}
          refresh={() => void spec.refetch()}
          canEdit={canEdit}
          archived={archived}
        />
      ) : spec.error ? (
        <p role="alert" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {(spec.error as Error).message}
        </p>
      ) : null}
      <SpecHistory slug={slug} canEdit={actor.type === 'human' || actor.type === 'lead'} archived={archived} />
    </main>
  );
}
