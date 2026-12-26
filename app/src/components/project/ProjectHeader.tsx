import { useId, useState, type CSSProperties, type FormEvent, type ReactNode } from 'react';
import { Link } from 'react-router';
import { useArchiveProject, useLinkProject, useUpdateProject } from '../../api/hooks';
import type { Actor, MergeMode, Project, ProjectPatch, ProjectStatus } from '../../api/types';
import { t } from '../../i18n';

/** Marks that nothing is there, and the sign that removes a link: signs, not words. */
const NONE = '—';
const REMOVE = '×';

const muted = { color: 'var(--wz-text-muted)' } as const;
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

const MERGE_MODES: MergeMode[] = ['local', 'pull_request'];

/** A project's description is one line of this many characters at most (the server's `MAX_SUMMARY`). */
const MAX_SUMMARY = 200;

/** The statuses the user may pick; the lead may pick the first two (plan §7). */
const STATUSES: ProjectStatus[] = ['scoping', 'active', 'done'];

export function statusLabel(status: ProjectStatus): string {
  return t(`projects.status.${status}`);
}

/** The Latin letters written plain: the table of `plain_letters` in `wzdr-core`, letter for letter. */
const PLAIN_LETTERS: [string, string][] = [
  ['àáâãäåāăą', 'a'], ['çćĉċč', 'c'], ['ďđð', 'd'], ['èéêëēĕėęě', 'e'], ['ĝğġģ', 'g'], ['ĥħ', 'h'],
  ['ìíîïĩīĭįı', 'i'], ['ĵ', 'j'], ['ķĸ', 'k'], ['ĺļľŀł', 'l'], ['ñńņňŉŋ', 'n'], ['òóôõöøōŏő', 'o'],
  ['ŕŗř', 'r'], ['śŝşšșſ', 's'], ['ţťŧț', 't'], ['ùúûüũūŭůűų', 'u'], ['ŵ', 'w'], ['ýÿŷ', 'y'],
  ['źżž', 'z'], ['æ', 'ae'], ['œ', 'oe'], ['ß', 'ss'], ['þ', 'th'], ['ĳ', 'ij'],
];
const PLAIN = new Map(
  PLAIN_LETTERS.flatMap(([letters, plain]) => [...letters].map((letter) => [letter, plain] as const)),
);

/** A name as a slug: lower-case letters, digits and `-`, as `wzdr init` writes it. */
export function slugOf(name: string): string {
  // An accent written as a mark after its letter is dropped.
  const plain = [...name.toLowerCase().replace(/[\u0300-\u036f]/g, '')]
    .map((c) => PLAIN.get(c) ?? c)
    .join('');
  const words = plain
    .split(/[^a-z0-9]+/)
    .filter((word) => word !== '');
  return words.length > 0 ? words.join('-') : 'project';
}

/** A row: a label, what it holds, and under it the server's refusal of the last change asked there. */
function Row({
  label,
  htmlFor,
  field,
  error,
  children,
}: {
  label: string;
  htmlFor?: string;
  field: string;
  error?: string | null;
  children: ReactNode;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1 text-sm" data-field={field}>
      {htmlFor ? (
        <label htmlFor={htmlFor} className="text-xs font-medium" style={muted}>
          {label}
        </label>
      ) : (
        <span className="text-xs font-medium" style={muted}>
          {label}
        </span>
      )}
      {children}
      {error ? (
        <p role="alert" data-field-error={field} className="text-sm" style={{ color: 'var(--wz-danger)' }}>
          {error}
        </p>
      ) : null}
    </div>
  );
}

/** A line of text kept as a draft; a button appears once it differs and sends it. Read-only when nobody may. */
function TextField({
  id,
  value,
  editable,
  mono,
  maxLength,
  onSave,
}: {
  id: string;
  value: string;
  editable: boolean;
  mono?: boolean;
  maxLength?: number;
  onSave: (value: string) => Promise<void>;
}) {
  const [draft, setDraft] = useState(value);
  const [pending, setPending] = useState(false);
  const font = mono ? { fontFamily: 'var(--wz-font-mono)' } : {};
  if (!editable) {
    return (
      <span id={id} className="min-w-0" style={{ overflowWrap: 'anywhere', ...font }}>
        {value === '' ? <span style={muted}>{NONE}</span> : value}
      </span>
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
    <form onSubmit={submit} className="flex min-w-0 items-center gap-2">
      <input
        id={id}
        type="text"
        value={draft}
        maxLength={maxLength}
        className="min-w-0 flex-1 px-2 py-1 text-sm"
        style={{ ...control, ...font }}
        onChange={(e) => setDraft(e.target.value.replace(/\n/g, ' '))}
      />
      {draft !== value ? (
        <button type="submit" disabled={pending} className="shrink-0 px-2 py-1 text-xs" style={quiet}>
          {t('projects.header.save')}
        </button>
      ) : null}
    </form>
  );
}

interface ProjectHeaderProps {
  project: Project;
  actor: Actor;
  /** Every project, to pick what this one builds on. */
  projects: Project[];
}

/**
 * A project's header: what it says of itself and who may change it. The user changes everything, how its cards
 * are merged included; the lead its description, its status between `scoping` and `active` and its links; an
 * agent reads. A change is sent at once
 * and its refusal shown under the field it was asked in (plan §7, §9.3).
 */
export function ProjectHeader({ project, actor, projects }: ProjectHeaderProps) {
  const ids = useId();
  const update = useUpdateProject();
  const archive = useArchiveProject();
  const link = useLinkProject();
  const [errors, setErrors] = useState<Record<string, string>>({});

  const isUser = actor.type === 'human';
  const isLead = actor.type === 'lead';
  const archived = project.archived_at != null;
  const setError = (field: string, message: string | null) =>
    setErrors((prev) => {
      const next = { ...prev };
      if (message === null) delete next[field];
      else next[field] = message;
      return next;
    });
  const fail = (field: string, err: unknown) =>
    setError(field, err instanceof Error ? err.message : String(err));

  const patch = async (field: string, body: ProjectPatch) => {
    setError(field, null);
    try {
      await update.mutateAsync({ slug: project.slug, patch: body });
    } catch (err) {
      fail(field, err);
    }
  };

  // The lead may not move a project to `done`, nor out of it.
  const mayMoveStatus = !archived && (isUser || (isLead && project.status !== 'done'));
  const statuses = isUser ? STATUSES : STATUSES.filter((status) => status !== 'done');
  const mayLink = !archived && (isUser || isLead);
  const linkable = projects.filter(
    (other) => other.slug !== project.slug && !other.archived_at && !project.builds_on.includes(other.slug),
  );

  const sendLink = async (to: string, linked: boolean) => {
    setError('links', null);
    try {
      await link.mutateAsync({ slug: project.slug, to, linked });
    } catch (err) {
      fail('links', err);
    }
  };

  const toggleArchive = async () => {
    setError('archive', null);
    try {
      await archive.mutateAsync({ slug: project.slug, archived: !archived });
    } catch (err) {
      fail('archive', err);
    }
  };

  const chip: CSSProperties = {
    backgroundColor: 'var(--wz-surface-muted)',
    color: 'var(--wz-text)',
    borderRadius: 'var(--wz-radius-sm)',
  };

  return (
    <header data-component="project-header" className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="min-w-0 text-lg font-semibold" style={{ overflowWrap: 'anywhere' }}>
          {project.name}
        </h2>
        {archived ? (
          <span className="px-1.5 text-xs" style={{ ...chip, color: 'var(--wz-neutral)' }} data-badge="archived">
            {t('projects.archived')}
          </span>
        ) : null}
      </div>

      <div className="grid min-w-0 grid-cols-1 gap-3 md:grid-cols-2">
        <Row label={t('projects.header.name')} htmlFor={`${ids}-name`} field="name" error={errors.name}>
          <TextField
            key={project.name}
            id={`${ids}-name`}
            value={project.name}
            editable={isUser && !archived}
            onSave={(name) => patch('name', { name })}
          />
        </Row>

        <Row label={t('projects.header.status')} htmlFor={`${ids}-status`} field="status" error={errors.status}>
          {mayMoveStatus ? (
            <select
              id={`${ids}-status`}
              value={project.status}
              className="w-full px-2 py-1 text-sm"
              style={control}
              onChange={(e) => void patch('status', { status: e.target.value as ProjectStatus })}
            >
              {statuses.map((status) => (
                <option key={status} value={status}>
                  {statusLabel(status)}
                </option>
              ))}
            </select>
          ) : (
            <span id={`${ids}-status`}>{statusLabel(project.status)}</span>
          )}
        </Row>

        <div className="md:col-span-2">
          <Row
            label={t('projects.header.description')}
            htmlFor={`${ids}-description`}
            field="description"
            error={errors.description}
          >
            <TextField
              key={project.description}
              id={`${ids}-description`}
              value={project.description}
              editable={(isUser || isLead) && !archived}
              maxLength={MAX_SUMMARY}
              onSave={(description) => patch('description', { description })}
            />
          </Row>
        </div>

        <Row label={t('projects.header.repo')} htmlFor={`${ids}-repo`} field="repo">
          <span id={`${ids}-repo`} className="min-w-0 text-xs" style={{ overflowWrap: 'anywhere', fontFamily: 'var(--wz-font-mono)' }}>
            {project.repo}
          </span>
        </Row>

        <Row label={t('projects.header.branch')} htmlFor={`${ids}-branch`} field="branch" error={errors.branch}>
          <TextField
            key={project.main_branch}
            id={`${ids}-branch`}
            value={project.main_branch}
            editable={isUser && !archived}
            mono
            onSave={(main_branch) => patch('branch', { main_branch })}
          />
          <span className="text-xs" style={muted}>
            {t('projects.header.branchHelp')}
          </span>
        </Row>

        <div className="md:col-span-2">
          <Row label={t('projects.header.verify')} htmlFor={`${ids}-verify`} field="verify" error={errors.verify}>
            <TextField
              key={project.verify_cmd ?? ''}
              id={`${ids}-verify`}
              value={project.verify_cmd ?? ''}
              editable={isUser && !archived}
              mono
              onSave={(verify_cmd) => patch('verify', { verify_cmd })}
            />
            {project.verify_cmd ? (
              <span className="text-xs" style={muted}>
                {t('projects.header.verifyHelp')}
              </span>
            ) : (
              <span data-unchecked className="text-xs font-medium" style={{ color: 'var(--wz-warning)' }}>
                {t('projects.verify.none')}
              </span>
            )}
          </Row>
        </div>

        <div className="md:col-span-2">
          <Row label={t('projects.header.merges')} htmlFor={`${ids}-merges`} field="merges" error={errors.merges}>
            {isUser && !archived ? (
              <select
                id={`${ids}-merges`}
                value={project.merge_mode}
                className="w-full px-2 py-1 text-sm md:w-auto md:self-start"
                style={control}
                onChange={(e) => void patch('merges', { merge_mode: e.target.value as MergeMode })}
              >
                {MERGE_MODES.map((mode) => (
                  <option key={mode} value={mode}>
                    {t(`projects.merges.${mode}`)}
                  </option>
                ))}
              </select>
            ) : (
              <span id={`${ids}-merges`}>{t(`projects.merges.${project.merge_mode}`)}</span>
            )}
          </Row>
        </div>

        <Row label={t('projects.header.buildsOn')} field="builds_on" error={errors.links}>
          <div className="flex min-w-0 flex-wrap items-center gap-1.5">
            {project.builds_on.length === 0 ? <span style={muted}>{NONE}</span> : null}
            {project.builds_on.map((slug) => (
              <span key={slug} className="inline-flex items-center gap-1 px-1.5 py-0.5 text-xs" style={chip} data-builds-on={slug}>
                <Link to={`/projects/${encodeURIComponent(slug)}`} className="underline-offset-2 hover:underline">
                  {slug}
                </Link>
                {mayLink ? (
                  <button
                    type="button"
                    aria-label={t('projects.header.unlink', { slug })}
                    className="px-0.5"
                    onClick={() => void sendLink(slug, false)}
                  >
                    {REMOVE}
                  </button>
                ) : null}
              </span>
            ))}
            {mayLink && linkable.length > 0 ? (
              <select
                aria-label={t('projects.header.link')}
                value=""
                className="px-1 py-0.5 text-xs"
                style={control}
                onChange={(e) => {
                  if (e.target.value !== '') void sendLink(e.target.value, true);
                }}
              >
                <option value="">{t('projects.header.linkPlaceholder')}</option>
                {linkable.map((other) => (
                  <option key={other.slug} value={other.slug}>
                    {other.slug}
                  </option>
                ))}
              </select>
            ) : null}
          </div>
        </Row>

        <Row label={t('projects.header.usedBy')} field="used_by">
          <div className="flex min-w-0 flex-wrap items-center gap-1.5" data-used-by>
            {project.used_by.length === 0 ? <span style={muted}>{NONE}</span> : null}
            {project.used_by.map((slug) => (
              <Link
                key={slug}
                to={`/projects/${encodeURIComponent(slug)}`}
                className="px-1.5 py-0.5 text-xs underline-offset-2 hover:underline"
                style={chip}
              >
                {slug}
              </Link>
            ))}
          </div>
        </Row>
      </div>

      {isUser ? (
        <Row label={t('projects.header.archive')} field="archive" error={errors.archive}>
          <div className="flex flex-wrap items-center gap-2">
            <button type="button" className="px-3 py-1 text-sm" style={quiet} disabled={archive.isPending} onClick={() => void toggleArchive()}>
              {archived ? t('projects.header.unarchive') : t('projects.header.archiveAction')}
            </button>
          </div>
        </Row>
      ) : null}
    </header>
  );
}
