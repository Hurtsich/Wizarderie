import { useParams } from 'react-router';
import { useProject, useProjects, useSpec } from '../api/hooks';
import type { Actor } from '../api/types';
import { ProjectHeader } from '../components/project/ProjectHeader';
import { Repositories } from '../components/project/Repositories';
import { SpecEditor } from '../components/project/SpecEditor';
import { SpecHistory } from '../components/project/SpecHistory';
import { t } from '../i18n';

/** A project's page: its header, its specification and the history of the specification. */
export function ProjectPage({ actor }: { actor: Actor }) {
  const { slug = '' } = useParams();
  const projects = useProjects();
  // The list says whether the project exists before anything is asked of its own address: a slug no project has
  // is a sentence, not a request answered 404 (which the browser logs as an error).
  const listed = projects.data?.find((p) => p.slug === slug);
  const project = useProject(listed ? slug : null);
  const spec = useSpec(listed ? slug : null);
  const shown = project.data ?? listed;

  if (projects.data !== undefined && listed === undefined) {
    return (
      <main data-page="project" className="mx-auto w-full max-w-5xl p-4">
        <h2 className="text-lg font-semibold">{slug}</h2>
        <p role="status" className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {t('projects.notFound')}
        </p>
      </main>
    );
  }
  if (shown === undefined) {
    return (
      <main data-page="project" className="mx-auto w-full max-w-5xl p-4">
        <h2 className="text-lg font-semibold">{slug}</h2>
        <p role="status" className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
          {projects.error ? (projects.error as Error).message : t('projects.loading')}
        </p>
      </main>
    );
  }

  const archived = shown.archived_at != null;
  // The user and the lead write the specification; an agent reads it.
  const canEdit = (actor.type === 'human' || actor.type === 'lead') && !archived;

  return (
    // Keyed: a draft, a refusal or an opened version belongs to the project it was made on, and « Save » would
    // send it to the one shown now.
    <main key={shown.slug} data-page="project" className="mx-auto flex w-full max-w-5xl min-w-0 flex-col gap-6 p-4">
      <ProjectHeader project={shown} actor={actor} projects={projects.data ?? []} />
      <Repositories project={shown} />
      {spec.data ? (
        <SpecEditor
          actor={actor}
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
