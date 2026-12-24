import { useId, useState, type CSSProperties, type FormEvent } from 'react';
import { useAddRepo, useRemoveRepo, useRepos, useUpdateRepo, useWhoami } from '../../api/hooks';
import type { Project, Repository } from '../../api/types';
import { t } from '../../i18n';

/** Marks that nothing is there: a sign, not a word. */
const NONE = '—';

const muted = { color: 'var(--wz-text-muted)' } as const;
const mono = { fontFamily: 'var(--wz-font-mono)' } as const;
const control: CSSProperties = {
  backgroundColor: 'var(--wz-surface)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border-strong)',
  borderRadius: 'var(--wz-radius-sm)',
  maxWidth: '100%',
};
const quiet: CSSProperties = {
  border: '1px solid var(--wz-border-strong)',
  borderRadius: 'var(--wz-radius)',
  color: 'var(--wz-text)',
};

/** What a project's own repository is called: its folder's name (a card that names none works there). */
export function ownRepoName(path: string): string {
  const parts = path.split('/').filter((part) => part !== '');
  return parts.length > 0 ? parts[parts.length - 1] : path;
}

function messageOf(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/** One field of a repository more: a draft, and a button that appears once it differs. */
function Field({
  label,
  value,
  editable,
  onSave,
}: {
  label: string;
  value: string;
  editable: boolean;
  onSave: (value: string) => Promise<void>;
}) {
  const [draft, setDraft] = useState(value);
  const [pending, setPending] = useState(false);
  if (!editable) {
    return (
      <div className="flex min-w-0 flex-col gap-0.5 text-xs">
        <span style={muted}>{label}</span>
        <span style={{ overflowWrap: 'anywhere', ...mono }}>{value === '' ? NONE : value}</span>
      </div>
    );
  }
  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (draft === value || pending) return;
    setPending(true);
    try {
      await onSave(draft);
    } finally {
      setPending(false);
    }
  };
  return (
    <form onSubmit={submit} className="flex min-w-0 flex-col gap-0.5 text-xs">
      <label>
        <span className="font-medium" style={muted}>
          {label}
        </span>
        <span className="flex min-w-0 items-center gap-2">
          <input
            type="text"
            value={draft}
            className="min-w-0 flex-1 px-2 py-1 text-sm"
            style={{ ...control, ...mono }}
            onChange={(e) => setDraft(e.target.value.replace(/\n/g, ' '))}
          />
          {draft !== value ? (
            <button type="submit" disabled={pending} className="shrink-0 px-2 py-1 text-xs" style={quiet}>
              {t('projects.header.save')}
            </button>
          ) : null}
        </span>
      </label>
    </form>
  );
}

function Own({ project }: { project: Project }) {
  return (
    <li
      data-repo={ownRepoName(project.repo)}
      data-repo-own="true"
      className="grid min-w-0 gap-2 p-2 md:grid-cols-3"
      style={{ border: '1px solid var(--wz-border)', borderRadius: 'var(--wz-radius)' }}
    >
      <div className="flex min-w-0 flex-col gap-0.5 text-xs">
        <span className="text-sm font-medium" style={{ overflowWrap: 'anywhere' }}>
          {ownRepoName(project.repo)}{' '}
          <span className="font-normal" style={muted}>
            {t('projects.repos.own')}
          </span>
        </span>
        <span style={{ overflowWrap: 'anywhere', ...mono }}>{project.repo}</span>
      </div>
      <div className="flex min-w-0 flex-col gap-0.5 text-xs">
        <span style={muted}>{t('projects.header.branch')}</span>
        <span style={{ overflowWrap: 'anywhere', ...mono }}>{project.main_branch}</span>
      </div>
      <div className="flex min-w-0 flex-col gap-0.5 text-xs">
        <span style={muted}>{t('projects.header.verify')}</span>
        {project.verify_cmd ? (
          <span style={{ overflowWrap: 'anywhere', ...mono }}>{project.verify_cmd}</span>
        ) : (
          <span style={{ color: 'var(--wz-warning)' }}>{t('projects.verify.none')}</span>
        )}
      </div>
    </li>
  );
}

function More({
  project,
  repo,
  canEdit,
}: {
  project: Project;
  repo: Repository;
  canEdit: boolean;
}) {
  const update = useUpdateRepo();
  const remove = useRemoveRepo();
  const [error, setError] = useState<string | null>(null);
  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
    } catch (err) {
      setError(messageOf(err));
    }
  };
  return (
    <li
      data-repo={repo.name}
      className="flex min-w-0 flex-col gap-1.5 p-2"
      style={{ border: '1px solid var(--wz-border)', borderRadius: 'var(--wz-radius)' }}
    >
      <div className="grid min-w-0 gap-2 md:grid-cols-3">
        <div className="flex min-w-0 flex-col gap-0.5 text-xs">
          <span className="text-sm font-medium" style={{ overflowWrap: 'anywhere' }}>
            {repo.name}
          </span>
          <span style={{ overflowWrap: 'anywhere', ...mono }}>{repo.path}</span>
        </div>
        <Field
          key={`b-${repo.main_branch}`}
          label={t('projects.header.branch')}
          value={repo.main_branch}
          editable={canEdit}
          onSave={(main_branch) =>
            run(() => update.mutateAsync({ slug: project.slug, name: repo.name, patch: { main_branch } }))
          }
        />
        <Field
          key={`v-${repo.verify_cmd ?? ''}`}
          label={t('projects.header.verify')}
          value={repo.verify_cmd ?? ''}
          editable={canEdit}
          onSave={(verify_cmd) =>
            run(() => update.mutateAsync({ slug: project.slug, name: repo.name, patch: { verify_cmd } }))
          }
        />
      </div>
      {repo.verify_cmd ? null : (
        <p className="text-xs" style={{ color: 'var(--wz-warning)' }}>
          {t('projects.verify.none')}
        </p>
      )}
      {canEdit ? (
        <div>
          <button
            type="button"
            disabled={remove.isPending}
            className="px-2 py-1 text-xs"
            style={quiet}
            aria-label={t('projects.repos.removeNamed', { name: repo.name })}
            onClick={() => void run(() => remove.mutateAsync({ slug: project.slug, name: repo.name }))}
          >
            {t('projects.repos.remove')}
          </button>
        </div>
      ) : null}
      {error ? (
        <p role="alert" data-repo-error={repo.name} className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {error}
        </p>
      ) : null}
    </li>
  );
}

function AddForm({ slug }: { slug: string }) {
  const ids = useId();
  const add = useAddRepo();
  const [path, setPath] = useState('');
  const [name, setName] = useState('');
  const [branch, setBranch] = useState('');
  const [verify, setVerify] = useState('');
  const [error, setError] = useState<string | null>(null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (path.trim() === '' || add.isPending) return;
    setError(null);
    try {
      await add.mutateAsync({
        slug,
        path: path.trim(),
        name: name.trim() === '' ? undefined : name.trim(),
        main_branch: branch.trim() === '' ? undefined : branch.trim(),
        verify_cmd: verify.trim() === '' ? undefined : verify.trim(),
      });
      setPath('');
      setName('');
      setBranch('');
      setVerify('');
    } catch (err) {
      setError(messageOf(err));
    }
  };

  const input = (id: string, value: string, set: (v: string) => void, placeholder?: string) => (
    <input
      id={id}
      type="text"
      value={value}
      placeholder={placeholder}
      className="min-w-0 px-2 py-1 text-sm"
      style={{ ...control, ...mono }}
      onChange={(e) => set(e.target.value.replace(/\n/g, ' '))}
    />
  );
  const label = (id: string, text: string) => (
    <label htmlFor={id} className="text-xs font-medium" style={muted}>
      {text}
    </label>
  );

  return (
    <form data-repo-form="true" onSubmit={submit} className="flex min-w-0 flex-col gap-2">
      <h4 className="text-xs font-semibold" style={muted}>
        {t('projects.repos.add')}
      </h4>
      <div className="flex min-w-0 flex-col gap-1">
        {label(`${ids}-path`, t('projects.repos.path'))}
        {input(`${ids}-path`, path, setPath, t('projects.create.repoPlaceholder'))}
        {error ? (
          <p role="alert" data-field-error="repo-path" className="text-sm" style={{ color: 'var(--wz-danger)' }}>
            {error}
          </p>
        ) : null}
      </div>
      <div className="grid min-w-0 gap-2 md:grid-cols-3">
        <div className="flex min-w-0 flex-col gap-1">
          {label(`${ids}-name`, t('projects.repos.name'))}
          {input(`${ids}-name`, name, setName)}
        </div>
        <div className="flex min-w-0 flex-col gap-1">
          {label(`${ids}-branch`, t('projects.header.branch'))}
          {input(`${ids}-branch`, branch, setBranch)}
        </div>
        <div className="flex min-w-0 flex-col gap-1">
          {label(`${ids}-verify`, t('projects.header.verify'))}
          {input(`${ids}-verify`, verify, setVerify)}
        </div>
      </div>
      <div>
        <button type="submit" disabled={add.isPending || path.trim() === ''} className="px-3 py-1 text-sm" style={quiet}>
          {t('projects.repos.submit')}
        </button>
      </div>
    </form>
  );
}

/**
 * A project's repositories (plan §9.4): its own first, then the repositories more by name. Only the user adds,
 * changes or removes one (the lead reads). A project with none more shows nothing to anybody but the user, who
 * needs the form to add the first.
 */
export function Repositories({ project }: { project: Project }) {
  const whoami = useWhoami();
  const repos = useRepos(project.slug);
  const isUser = whoami.data?.type === 'human';
  const archived = project.archived_at != null;
  const list = repos.data ?? [];
  const canEdit = isUser && !archived;

  if (list.length === 0 && !canEdit) return null;

  return (
    <section data-component="repositories" aria-labelledby={`repos-${project.slug}`} className="flex min-w-0 flex-col gap-2">
      <h3 id={`repos-${project.slug}`} className="text-sm font-semibold">
        {t('projects.repos.title')}
      </h3>
      <ul className="m-0 flex list-none flex-col gap-2 p-0">
        <Own project={project} />
        {list.map((repo) => (
          <More key={repo.name} project={project} repo={repo} canEdit={canEdit} />
        ))}
      </ul>
      {canEdit ? <AddForm slug={project.slug} /> : null}
    </section>
  );
}
