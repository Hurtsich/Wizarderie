import { useState, type FormEvent } from 'react';
import { useRepos } from '../api/hooks';
import type { Actor, CreateCardBody, Priority, Role, Status } from '../api/types';
import { t } from '../i18n';
import { ownRepoName } from './project/Repositories';
import { useModalDialog } from './dialog';

interface NewCardDialogProps {
  open: boolean;
  projectSlug: string;
  projectName?: string;
  /** The path of the project's own repository: the select names it by its folder. */
  projectRepo?: string;
  actor: Actor;
  roles: Role[];
  onClose: () => void;
  onCreate: (body: CreateCardBody) => Promise<void>;
}

const CREATE_STATUSES: Status[] = ['backlog', 'todo', 'in_progress', 'review'];
const PRIORITIES: Priority[] = ['low', 'medium', 'high', 'urgent'];

export function NewCardDialog({
  open,
  projectSlug,
  projectName,
  projectRepo,
  actor,
  roles,
  onClose,
  onCreate,
}: NewCardDialogProps) {
  const isAgent = actor.type === 'agent';
  const { dialogRef, onKeyDown } = useModalDialog(open, onClose);
  const [title, setTitle] = useState('');
  const [description, setDescription] = useState('');
  const [status, setStatus] = useState<Status>('backlog');
  const [priority, setPriority] = useState<Priority>('medium');
  const [assignee, setAssignee] = useState('');
  const [reviewer, setReviewer] = useState('');
  const [repo, setRepo] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const repos = useRepos(open && projectSlug !== '' ? projectSlug : null).data ?? [];
  // The board keeps this dialog mounted: a repository is one project's, so no choice outlives a closing.
  const openedOn = open ? projectSlug : null;
  const [repoFor, setRepoFor] = useState(openedOn);
  if (repoFor !== openedOn) {
    setRepoFor(openedOn);
    setRepo('');
  }

  if (!open) return null;

  const workRoles = roles.filter((r) => r.active && r.duty === 'work').map((r) => r.name);
  const reviewRoles = roles.filter((r) => r.active && r.duty === 'review').map((r) => r.name);

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = title.trim();
    if (!trimmed) return;
    setSubmitting(true);
    try {
      await onCreate({
        project: projectSlug,
        title: trimmed,
        description,
        status: isAgent ? 'backlog' : status,
        priority,
        assignee: assignee || undefined,
        reviewer: reviewer || undefined,
        repo: repo || undefined,
        proposal: isAgent,
      });
      setTitle('');
      setDescription('');
      setStatus('backlog');
      setPriority('medium');
      setAssignee('');
      setReviewer('');
      setRepo('');
      onClose();
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center p-4"
      style={{ backgroundColor: 'var(--wz-overlay)' }}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="new-card-title"
        onKeyDown={onKeyDown}
        className="w-full max-w-lg p-5"
        style={{
          backgroundColor: 'var(--wz-surface)',
          color: 'var(--wz-text)',
          border: '1px solid var(--wz-border)',
          borderRadius: 'var(--wz-radius-lg)',
          boxShadow: 'var(--wz-shadow-md)',
        }}
      >
        <div className="mb-4 flex items-center justify-between gap-2">
          <div className="flex min-w-0 items-baseline gap-2">
            <h2 id="new-card-title" className="text-base font-semibold">
              {isAgent ? t('newCard.proposalTitle') : t('newCard.title')}
            </h2>
            {projectName ? (
              <span className="truncate text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                {projectName}
              </span>
            ) : null}
          </div>
          <button
            type="button"
            onClick={onClose}
            className="cursor-pointer text-xs underline"
            style={{ color: 'var(--wz-text-muted)' }}
          >
            {t('panel.close')}
          </button>
        </div>

        <form onSubmit={(e) => void handleSubmit(e)} className="flex flex-col gap-3">
          <label className="flex flex-col gap-1 text-xs font-medium">
            <span>{t('newCard.titleLabel')}</span>
            <input
              type="text"
              required
              data-autofocus
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder={t('newCard.titlePlaceholder')}
              className="px-2.5 py-1.5 text-sm font-normal"
              style={{
                backgroundColor: 'var(--wz-bg)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius)',
              }}
            />
          </label>

          <label className="flex flex-col gap-1 text-xs font-medium">
            <span>{t('newCard.descriptionLabel')}</span>
            <textarea
              rows={4}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder={t('newCard.descriptionPlaceholder')}
              className="px-2.5 py-1.5 text-sm font-normal"
              style={{
                backgroundColor: 'var(--wz-bg)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius)',
              }}
            />
          </label>

          <div className="grid grid-cols-2 gap-3">
            {!isAgent ? (
              <label className="flex flex-col gap-1 text-xs font-medium">
                <span>{t('newCard.statusLabel')}</span>
                <select
                  value={status}
                  onChange={(e) => setStatus(e.target.value as Status)}
                  className="px-2 py-1.5 text-sm font-normal"
                  style={{
                    backgroundColor: 'var(--wz-bg)',
                    color: 'var(--wz-text)',
                    border: '1px solid var(--wz-border)',
                    borderRadius: 'var(--wz-radius)',
                  }}
                >
                  {CREATE_STATUSES.map((s) => (
                    <option key={s} value={s}>
                      {t(`status.${s}`)}
                    </option>
                  ))}
                </select>
              </label>
            ) : null}

            <label className="flex flex-col gap-1 text-xs font-medium">
              <span>{t('newCard.priorityLabel')}</span>
              <select
                value={priority}
                onChange={(e) => setPriority(e.target.value as Priority)}
                className="px-2 py-1.5 text-sm font-normal"
                style={{
                  backgroundColor: 'var(--wz-bg)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                {PRIORITIES.map((p) => (
                  <option key={p} value={p}>
                    {t(`priority.${p}`)}
                  </option>
                ))}
              </select>
            </label>

            <label className="flex flex-col gap-1 text-xs font-medium">
              <span>{t('newCard.assigneeLabel')}</span>
              <select
                value={assignee}
                onChange={(e) => setAssignee(e.target.value)}
                className="px-2 py-1.5 text-sm font-normal"
                style={{
                  backgroundColor: 'var(--wz-bg)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                <option value="">{t('card.unassigned')}</option>
                <option value="user">{t('auth.actorHuman')}</option>
                <option value="lead">{t('auth.actorLead')}</option>
                {workRoles.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
            </label>

            <label className="flex flex-col gap-1 text-xs font-medium">
              <span>{t('newCard.reviewerLabel')}</span>
              <select
                value={reviewer}
                onChange={(e) => setReviewer(e.target.value)}
                className="px-2 py-1.5 text-sm font-normal"
                style={{
                  backgroundColor: 'var(--wz-bg)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                <option value="">{t('card.unassigned')}</option>
                <option value="user">{t('auth.actorHuman')}</option>
                <option value="lead">{t('auth.actorLead')}</option>
                {reviewRoles.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
          </div>

          {repos.length > 0 ? (
            <label className="flex flex-col gap-1 text-xs font-medium">
              <span>{t('newCard.repoLabel')}</span>
              <select
                value={repo}
                onChange={(e) => setRepo(e.target.value)}
                className="px-2 py-1.5 text-sm font-normal"
                style={{
                  backgroundColor: 'var(--wz-bg)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                <option value="">{ownRepoName(projectRepo ?? projectSlug)}</option>
                {repos.map((r) => (
                  <option key={r.name} value={r.name}>
                    {r.name}
                  </option>
                ))}
              </select>
            </label>
          ) : null}

          <div className="mt-2 flex justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              className="cursor-pointer px-3 py-1.5 text-sm"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('newCard.cancel')}
            </button>
            <button
              type="submit"
              disabled={submitting}
              className="cursor-pointer px-3 py-1.5 text-sm font-medium"
              style={{
                backgroundColor: 'var(--wz-accent)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {isAgent ? t('newCard.submitProposal') : t('newCard.submit')}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
