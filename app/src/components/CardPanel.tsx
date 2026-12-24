import { useEffect, useState, type FormEvent, useRef } from 'react';
import { ApiError } from '../api/client';
import {
  useAnswerRequest,
  useArchiveCard,
  useAskRequest,
  useCard,
  useCardComments,
  useCardRequests,
  useCardRuns,
  useCardWhy,
  useFreezeCard,
  useMessageRun,
  useMoveCard,
  useProjects,
  usePostComment,
  useRelaunchCard,
  useRepos,
  useReviewCard,
  useStopRun,
  useTakeCard,
  useTriageProposal,
  useUnfreezeCard,
  useUpdateCard,
  useWithdrawRequest,
} from '../api/hooks';
import type {
  Actor,
  Priority,
  RequestForm,
  RequestKind,
  Role,
  Status,
} from '../api/types';
import { commentText } from './systemText';
import { CardDeliverables } from './deliverables/CardDeliverables';
import { actorName, byActor, t } from '../i18n';
import { formatShortTime, webAddress } from './CardTile';
import { Changes } from './changes/Changes';
import { ownRepoName } from './project/Repositories';
import { GestureDialog } from './GestureDialog';
import { useModalDialog } from './dialog';
import { MarkdownText } from './MarkdownText';
import { RequestList } from './RequestList';
import { RunList } from './RunList';
import { StateMark } from './StateMark';
import { WhyLine } from './WhyLine';

interface CardPanelProps {
  cardId: number;
  actor: Actor;
  roles: Role[];
  onClose: () => void;
  onSelectCard: (cardId: number) => void;
  onError: (message: string) => void;
}

const ALL_STATUSES: Status[] = ['backlog', 'todo', 'in_progress', 'review', 'done'];
const PRIORITIES: Priority[] = ['low', 'medium', 'high', 'urgent'];

/**
 * Gives the focus back to the tile of the card the sheet was opened on, when the sheet's window could
 * not: a browser that does not focus a clicked button, or a tile that was drawn again since (its card
 * changed column). Declared after `useModalDialog`, so it looks once that one has done its part.
 */
function useReturnToTile(cardId: number) {
  const opened = useRef(cardId);
  useEffect(
    () => () => {
      const active = document.activeElement;
      if (active && active !== document.body && active.isConnected) return;
      document
        .querySelector<HTMLElement>(`[data-card-id="${opened.current}"] button`)
        ?.focus({ preventScroll: true });
    },
    [],
  );
}

export function CardPanel({
  cardId,
  actor,
  roles,
  onClose,
  onSelectCard,
  onError,
}: CardPanelProps) {
  const { data: detail, isLoading } = useCard(cardId);
  const { data: comments = [] } = useCardComments(cardId);
  const { data: runs = [] } = useCardRuns(cardId);
  const { data: requests = [] } = useCardRequests(cardId);
  // The panel draws the repository line only for a project of several repositories.
  const { data: projects = [] } = useProjects();
  const project = projects.find((p) => p.id === detail?.project_id) ?? null;
  const { data: repos = [] } = useRepos(project?.slug ?? null);
  const { data: why, isLoading: whyLoading } = useCardWhy(cardId);

  const updateCard = useUpdateCard();
  const moveCard = useMoveCard();
  const takeCard = useTakeCard();
  const reviewCard = useReviewCard();
  const freezeCard = useFreezeCard();
  const unfreezeCard = useUnfreezeCard();
  const relaunchCard = useRelaunchCard();
  const archiveCard = useArchiveCard();
  const triageProposal = useTriageProposal();
  const postComment = usePostComment();
  const askRequest = useAskRequest();
  const stopRun = useStopRun();
  const messageRun = useMessageRun();
  const answerRequest = useAnswerRequest();
  const withdrawRequest = useWithdrawRequest();

  const [editing, setEditing] = useState(false);
  const [editTitle, setEditTitle] = useState('');
  const [editDescription, setEditDescription] = useState('');
  const [editPriority, setEditPriority] = useState<Priority>('medium');
  const [editAssignee, setEditAssignee] = useState('');
  const [editReviewer, setEditReviewer] = useState('');
  const [confirmValidate, setConfirmValidate] = useState(false);

  const [commentBody, setCommentBody] = useState('');
  const [reviewComment, setReviewComment] = useState('');
  const [proposalNote, setProposalNote] = useState('');
  const [freezeReason, setFreezeReason] = useState('');
  const [showFreezeForm, setShowFreezeForm] = useState(false);
  const [showRequestForm, setShowRequestForm] = useState(false);
  const [showGestureDialog, setShowGestureDialog] = useState(false);
  const [requestKind, setRequestKind] = useState<RequestKind>('decision');
  const [requestText, setRequestText] = useState('');
  const [requestOptions, setRequestOptions] = useState<string[]>(['', '']);
  const [requestFreeze, setRequestFreeze] = useState(true);

  useEffect(() => {
    setEditing(false);
    setShowFreezeForm(false);
    setShowRequestForm(false);
    setShowGestureDialog(false);
    setCommentBody('');
    setReviewComment('');
    setProposalNote('');
    setFreezeReason('');
    setRequestText('');
    setRequestOptions(['', '']);
    setConfirmValidate(false);
  }, [cardId]);

  const dialogRef = useModalDialog(true, onClose);
  useReturnToTile(cardId);

  const runAction = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
    } catch (err) {
      if (err instanceof ApiError) {
        onError(err.message);
      } else if (err instanceof Error) {
        onError(err.message);
      }
    }
  };

  if (isLoading || !detail) {
    return (
      <div
        className="fixed inset-0 z-30 flex justify-end"
        style={{ backgroundColor: 'var(--wz-overlay)' }}
        onClick={onClose}
      >
        <aside
          ref={dialogRef}
          role="dialog"
          aria-modal="true"
          aria-label={t('panel.loading')}
          className="h-full w-full max-w-2xl overflow-y-auto p-5"
          style={{
            backgroundColor: 'var(--wz-surface)',
            color: 'var(--wz-text)',
            borderLeft: '1px solid var(--wz-border)',
          }}
          onClick={(e) => e.stopPropagation()}
        >
          <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
            {t('panel.loading')}
          </p>
        </aside>
      </div>
    );
  }

  const card = detail;
  const isHuman = actor.type === 'human';
  const isLead = actor.type === 'lead';
  const isHumanOrLead = isHuman || isLead;
  const isOwnAgent = actor.type === 'agent' && actor.card === card.id;
  const isArchived = card.archived_at != null;

  const canEdit = isHumanOrLead && !isArchived;
  const canComment = (isHumanOrLead || isOwnAgent) && !isArchived;
  const canFreeze = (isHumanOrLead || isOwnAgent) && !isArchived;
  const canUnfreeze = canFreeze && card.frozen != null;
  const canTake = isHumanOrLead && !isArchived && card.status !== 'done';
  const canRelaunch = isHumanOrLead && !isArchived && card.running == null;
  const canArchive = !isArchived && (isHuman || (isLead && card.status !== 'done'));
  const canTriageProposal = isHumanOrLead && !isArchived && card.proposal === 'open';

  // One rule says whether the lead may validate this card, and the server answers it in the card's
  // reason: nothing here copies its conditions, and nothing is offered while the reason loads.
  const leadMayValidate = why?.why.code === 'awaiting_validation' && why.why.delegation;
  // The reason says whether the card is approved and waits for its validation: only then is
  // Valider the panel's first offer. Before that it stays second and asks, saying what is missing.
  const awaitingValidation = why?.why.code === 'awaiting_validation';
  const canValidate =
    !isArchived && card.status !== 'done' && (isHuman || (isLead && leadMayValidate));
  // A card that came back was read: its return, or its reviewer's verdict, is what is said of it.
  const whatIsMissing = () => {
    if (card.returned_cause) {
      return t('panel.validateReturned', { cause: t(`cause.${card.returned_cause}`) });
    }
    if (card.review_state === 'changes_requested') return t('panel.validateChanges');
    if (card.status === 'backlog' || card.status === 'todo') return t('panel.validateNotStarted');
    return card.status === 'in_progress'
      ? t('panel.validateAtWork')
      : t('panel.validateNotApproved');
  };

  const canReopen = isHuman && !isArchived && card.status === 'done';

  const canReview =
    !isArchived &&
    card.status === 'review' &&
    card.review_state !== 'approved' &&
    ((isHuman && card.assignee !== 'user') ||
      (isLead && card.assignee !== 'lead') ||
      (isOwnAgent && actor.kind === 'review'));

  const canAskRequest = (isHumanOrLead || isOwnAgent) && !isArchived;
  // The user creates their own cards; the lead asks the user for a gesture.
  const canAskGesture = isLead && !isArchived;

  const moveTargets: Status[] = isHuman
    ? ALL_STATUSES.filter((s) => s !== card.status)
    : isLead
      ? card.status === 'done'
        ? []
        : ALL_STATUSES.filter((s) => s !== card.status && (s !== 'done' || canValidate))
      : isOwnAgent && actor.kind === 'work' && card.status === 'in_progress'
        ? ['review']
        : [];

  const workRoles = roles.filter((r) => r.active && r.duty === 'work').map((r) => r.name);
  const reviewRoles = roles.filter((r) => r.active && r.duty === 'review').map((r) => r.name);

  const startEdit = () => {
    setEditTitle(card.title);
    setEditDescription(card.description);
    setEditPriority(card.priority);
    setEditAssignee(card.assignee ?? '');
    setEditReviewer(card.reviewer ?? '');
    setEditing(true);
  };

  const handleSaveEdit = async (e: FormEvent) => {
    e.preventDefault();
    await runAction(async () => {
      await updateCard.mutateAsync({
        id: card.id,
        patch: {
          title: editTitle.trim() || card.title,
          description: editDescription,
          priority: editPriority,
          assignee: editAssignee,
          reviewer: editReviewer,
        },
      });
      setEditing(false);
    });
  };

  const handleComment = async (e: FormEvent) => {
    e.preventDefault();
    const body = commentBody.trim();
    if (!body) return;
    await runAction(async () => {
      await postComment.mutateAsync({ id: card.id, body: { body } });
      setCommentBody('');
    });
  };

  const handleFreeze = async (e: FormEvent) => {
    e.preventDefault();
    const reason = freezeReason.trim();
    if (!reason) return;
    await runAction(async () => {
      await freezeCard.mutateAsync({ id: card.id, body: { reason } });
      setFreezeReason('');
      setShowFreezeForm(false);
    });
  };

  const handleAskRequest = async (e: FormEvent) => {
    e.preventDefault();
    const text = requestText.trim();
    if (!text) return;
    // The panel asks in one line: a decision recommends its first option and gives the question
    // as its reason, a trial has the question for its one step. A richer form comes by `--source`.
    const labels =
      requestKind === 'decision' ? requestOptions.map((opt) => opt.trim()).filter(Boolean) : [];
    const form: RequestForm = {
      options: labels.map((label, i) => ({
        id: `o${i + 1}`,
        label,
        implies: '',
        pros: [],
        cons: [],
        recommended: i === 0,
      })),
      why: requestKind === 'decision' ? text : '',
      steps: requestKind === 'trial' ? [text] : [],
    };
    await runAction(async () => {
      await askRequest.mutateAsync({
        id: card.id,
        body: {
          kind: requestKind,
          text,
          form,
          freeze: requestFreeze,
        },
      });
      setRequestText('');
      setRequestOptions(['', '']);
      setShowRequestForm(false);
    });
  };

  // A freeze that waits for a request has the request, and its answer, right under it.
  const frozenByRequest = card.frozen?.until_request != null;
  // The reason is said once: the banner of a freeze is the card's reason, and the request below
  // says the words of its own.
  const frozenSaid =
    card.frozen != null &&
    requests.some(
      (r) => r.id === card.frozen?.until_request && r.text.trim() === card.frozen.reason.trim(),
    );

  const requestsSection = (
    <section className="flex flex-col gap-2">
      <div className="flex items-center justify-between">
        <h3
          className="text-xs font-semibold uppercase"
          style={{ color: 'var(--wz-text-muted)' }}
        >
          {t('panel.requests')}
        </h3>
        {canAskRequest ? (
          <button
            type="button"
            onClick={() => setShowRequestForm((v) => !v)}
            className="cursor-pointer text-xs underline"
            style={{ color: 'var(--wz-accent)' }}
          >
            {t('panel.askRequest')}
          </button>
        ) : null}
      </div>

      {showRequestForm && canAskRequest ? (
        <form
          onSubmit={(e) => void handleAskRequest(e)}
          className="flex flex-col gap-2 p-2.5 text-xs"
          style={{
            backgroundColor: 'var(--wz-surface-muted)',
            borderRadius: 'var(--wz-radius)',
          }}
        >
          <div className="flex items-center gap-2">
            <span>{t('panel.requestKind')}</span>
            <select
              value={requestKind}
              onChange={(e) => setRequestKind(e.target.value as RequestKind)}
              className="px-2 py-1"
              style={{
                backgroundColor: 'var(--wz-surface)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius-sm)',
              }}
            >
              <option value="decision">{t('request.kind.decision')}</option>
              <option value="trial">{t('request.kind.trial')}</option>
              <option value="validation">{t('request.kind.validation')}</option>
            </select>
          </div>
          <textarea
            rows={2}
            required
            value={requestText}
            onChange={(e) => setRequestText(e.target.value)}
            placeholder={t('panel.requestTextPlaceholder')}
            className="px-2 py-1"
            style={{
              backgroundColor: 'var(--wz-surface)',
              color: 'var(--wz-text)',
              border: '1px solid var(--wz-border)',
              borderRadius: 'var(--wz-radius-sm)',
            }}
          />
          {requestKind === 'decision' ? (
            <div className="flex flex-col gap-1.5">
              <div className="flex items-center justify-between">
                <span style={{ color: 'var(--wz-text-muted)' }}>
                  {t('panel.requestOptions')}
                </span>
                {requestOptions.length < 5 ? (
                  <button
                    type="button"
                    onClick={() => setRequestOptions((prev) => [...prev, ''])}
                    className="cursor-pointer underline"
                    style={{ color: 'var(--wz-accent)' }}
                  >
                    {t('panel.addRequestOption')}
                  </button>
                ) : null}
              </div>
              {requestOptions.map((opt, idx) => (
                <div key={idx} className="flex items-center gap-1.5">
                  <input
                    type="text"
                    required
                    value={opt}
                    onChange={(e) =>
                      setRequestOptions((prev) =>
                        prev.map((item, i) => (i === idx ? e.target.value : item)),
                      )
                    }
                    placeholder={t('panel.requestOptionPlaceholder', { index: idx + 1 })}
                    className="min-w-0 flex-1 px-2 py-1"
                    style={{
                      backgroundColor: 'var(--wz-surface)',
                      color: 'var(--wz-text)',
                      border: '1px solid var(--wz-border)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  />
                  {requestOptions.length > 2 ? (
                    <button
                      type="button"
                      onClick={() =>
                        setRequestOptions((prev) => prev.filter((_, i) => i !== idx))
                      }
                      className="cursor-pointer underline"
                      style={{ color: 'var(--wz-text-muted)' }}
                    >
                      {t('panel.removeRequestOption')}
                    </button>
                  ) : null}
                </div>
              ))}
            </div>
          ) : null}
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={requestFreeze}
              onChange={(e) => setRequestFreeze(e.target.checked)}
            />
            <span>{t('panel.requestFreeze')}</span>
          </label>
          <div className="flex justify-end">
            <button
              type="submit"
              className="cursor-pointer px-2.5 py-1 font-medium"
              style={{
                backgroundColor: 'var(--wz-accent)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius-sm)',
              }}
            >
              {t('panel.submitRequest')}
            </button>
          </div>
        </form>
      ) : null}

      <RequestList
        requests={requests}
        actor={actor}
        onAnswer={(requestId, body) =>
          runAction(() => answerRequest.mutateAsync({ requestId, body }))
        }
        onWithdraw={(requestId) =>
          runAction(() => withdrawRequest.mutateAsync(requestId))
        }
      />
    </section>
  );

  return (
    <div
      className="fixed inset-0 z-30 flex justify-end"
      style={{ backgroundColor: 'var(--wz-overlay)' }}
      onClick={onClose}
    >
      <aside
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="card-panel-title"
        className="flex h-full w-full max-w-2xl min-w-0 flex-col gap-5 overflow-x-hidden overflow-y-auto p-5"
        style={{
          backgroundColor: 'var(--wz-surface)',
          color: 'var(--wz-text)',
          borderLeft: '1px solid var(--wz-border)',
          boxShadow: 'var(--wz-shadow-md)',
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <header className="flex items-start justify-between gap-3">
          <div className="min-w-0 flex-1">
            <div className="mb-1 flex flex-wrap items-center gap-1.5 text-xs">
              <span className="font-mono" style={{ color: 'var(--wz-text-muted)' }}>
                {t('card.idPrefix', { id: card.id })}
              </span>
              <span
                className="px-1.5 py-0.5 font-medium"
                style={{
                  backgroundColor: 'var(--wz-surface-muted)',
                  color: 'var(--wz-text)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t(`status.${card.status}`)}
              </span>
              <span
                className="px-1.5 py-0.5 font-medium"
                style={{
                  backgroundColor: 'var(--wz-surface-muted)',
                  color: 'var(--wz-text-muted)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t(`priority.${card.priority}`)}
              </span>
              {card.merged_at != null ? (
                <span
                  data-badge="merged"
                  className="px-1.5 py-0.5 font-medium"
                  style={{
                    backgroundColor: 'var(--wz-success-soft)',
                    color: 'var(--wz-success)',
                    borderRadius: 'var(--wz-radius-sm)',
                  }}
                >
                  <StateMark shape="check" />
                  {t('card.merged')}
                </span>
              ) : null}
              {isArchived ? (
                <span
                  className="px-1.5 py-0.5 font-medium"
                  style={{
                    backgroundColor: 'var(--wz-neutral-soft)',
                    color: 'var(--wz-neutral)',
                    borderRadius: 'var(--wz-radius-sm)',
                  }}
                >
                  <StateMark shape="square" />
                  {t('card.archived')}
                </span>
              ) : null}
            </div>
            <h2
              id="card-panel-title"
              className="break-words text-lg font-semibold"
              style={{ overflowWrap: 'anywhere' }}
            >
              {card.title}
            </h2>
            {card.gesture_for != null ? (
              <button
                type="button"
                data-gesture-origin={card.gesture_for}
                onClick={() => onSelectCard(card.gesture_for as number)}
                className="mt-1 cursor-pointer text-left text-xs underline"
                style={{ color: 'var(--wz-accent)' }}
              >
                {t('card.gestureFrom', { id: card.gesture_for })}
              </button>
            ) : null}
          </div>

          <div className="flex shrink-0 items-center gap-2">
            {canEdit && !editing ? (
              <button
                type="button"
                onClick={startEdit}
                className="cursor-pointer px-2.5 py-1 text-xs font-medium"
                style={{
                  backgroundColor: 'var(--wz-surface-muted)',
                  color: 'var(--wz-text)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                {t('panel.edit')}
              </button>
            ) : null}
            <button
              type="button"
              onClick={onClose}
              className="cursor-pointer px-2.5 py-1 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('panel.close')}
            </button>
          </div>
        </header>

        {card.frozen && why?.why.code === 'frozen' ? null : (
          <section className="flex flex-col gap-1.5">
            <h3 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
              {t('panel.why')}
            </h3>
            <WhyLine why={why} loading={whyLoading} viewer={actor} />
          </section>
        )}

        {card.frozen ? (
          <section
            data-panel-frozen="true"
            data-why-code={why?.why.code === 'frozen' ? 'frozen' : undefined}
            className="flex flex-col gap-1 p-3 text-xs"
            style={{
              backgroundColor: 'var(--wz-warning-soft)',
              color: 'var(--wz-warning)',
              border: '1px solid var(--wz-warning)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <span className="font-semibold">
                {t('card.frozenSince', {
                  by: byActor(card.frozen.by, actor),
                  since: formatShortTime(card.frozen.since),
                })}
              </span>
              {canUnfreeze ? (
                <button
                  type="button"
                  onClick={() => void runAction(() => unfreezeCard.mutateAsync(card.id))}
                  className="cursor-pointer font-semibold underline"
                >
                  {t('panel.thaw')}
                </button>
              ) : null}
            </div>
            {frozenSaid ? null : (
              <p style={{ color: 'var(--wz-text)', overflowWrap: 'anywhere' }}>
                {card.frozen.reason}
              </p>
            )}
            {card.frozen.until_cards.length > 0 ? (
              <span>
                {t('card.frozenUntilCards', { cards: card.frozen.until_cards.join(', ') })}
              </span>
            ) : null}
            {card.frozen.until_request != null ? (
              <span>{t('card.frozenUntilRequest', { id: card.frozen.until_request })}</span>
            ) : null}
          </section>
        ) : null}

        {frozenByRequest ? requestsSection : null}

        {editing ? (
          <form onSubmit={(e) => void handleSaveEdit(e)} className="flex flex-col gap-3">
            <label className="flex flex-col gap-1 text-xs font-medium">
              <span>{t('panel.titleField')}</span>
              <input
                type="text"
                required
                value={editTitle}
                onChange={(e) => setEditTitle(e.target.value)}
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
              <span>{t('panel.descriptionField')}</span>
              <textarea
                rows={6}
                value={editDescription}
                onChange={(e) => setEditDescription(e.target.value)}
                className="px-2.5 py-1.5 text-sm font-normal"
                style={{
                  backgroundColor: 'var(--wz-bg)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              />
            </label>

            <div className="grid grid-cols-3 gap-2">
              <label className="flex flex-col gap-1 text-xs font-medium">
                <span>{t('panel.priority')}</span>
                <select
                  value={editPriority}
                  onChange={(e) => setEditPriority(e.target.value as Priority)}
                  className="px-2 py-1 text-xs font-normal"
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
                <span>{t('panel.assigneeField')}</span>
                <select
                  value={editAssignee}
                  onChange={(e) => setEditAssignee(e.target.value)}
                  className="px-2 py-1 text-xs font-normal"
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
                <span>{t('panel.reviewerField')}</span>
                <select
                  value={editReviewer}
                  onChange={(e) => setEditReviewer(e.target.value)}
                  className="px-2 py-1 text-xs font-normal"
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

            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setEditing(false)}
                className="cursor-pointer px-3 py-1 text-xs"
                style={{
                  backgroundColor: 'var(--wz-surface-muted)',
                  color: 'var(--wz-text)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                {t('panel.cancel')}
              </button>
              <button
                type="submit"
                className="cursor-pointer px-3 py-1 text-xs font-medium"
                style={{
                  backgroundColor: 'var(--wz-accent)',
                  color: 'var(--wz-text-inverse)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                {t('panel.save')}
              </button>
            </div>
          </form>
        ) : (
          <>
            <dl className="grid grid-cols-2 gap-2 text-xs sm:grid-cols-4">
              <div>
                <dt style={{ color: 'var(--wz-text-muted)' }}>{t('panel.assigneeField')}</dt>
                <dd className="font-medium">{card.assignee ? actorName(card.assignee) : t('card.unassigned')}</dd>
              </div>
              <div>
                <dt style={{ color: 'var(--wz-text-muted)' }}>{t('panel.reviewerField')}</dt>
                <dd className="font-medium">{card.reviewer ? actorName(card.reviewer) : t('card.unassigned')}</dd>
              </div>
              <div>
                <dt style={{ color: 'var(--wz-text-muted)' }}>{t('panel.status')}</dt>
                <dd className="font-medium">{t(`status.${card.status}`)}</dd>
              </div>
              <div>
                <dt style={{ color: 'var(--wz-text-muted)' }}>{t('panel.priority')}</dt>
                <dd className="font-medium">{t(`priority.${card.priority}`)}</dd>
              </div>
            </dl>

            {card.pull_request ? (
              <div data-field="pull-request" className="flex flex-col gap-1 text-xs">
                <span style={{ color: 'var(--wz-text-muted)' }}>{t('projects.pullRequest')}</span>
                {webAddress(card.pull_request) ? (
                  <a
                    href={card.pull_request}
                    target="_blank"
                    rel="noreferrer noopener"
                    className="self-start font-medium underline"
                    style={{ color: 'var(--wz-accent)', overflowWrap: 'anywhere' }}
                  >
                    {card.pull_request}
                  </a>
                ) : (
                  <span className="font-medium" style={{ overflowWrap: 'anywhere' }}>
                    {card.pull_request}
                  </span>
                )}
              </div>
            ) : null}

            {project !== null && repos.length > 0 ? (
              <div data-field="repo" className="flex flex-col gap-1 text-xs">
                <label htmlFor="card-panel-repo" style={{ color: 'var(--wz-text-muted)' }}>
                  {t('panel.repoField')}
                </label>
                {canEdit && runs.length === 0 ? (
                  <select
                    id="card-panel-repo"
                    value={card.repo ?? ''}
                    onChange={(e) =>
                      void runAction(() =>
                        updateCard.mutateAsync({ id: card.id, patch: { repo: e.target.value } }),
                      )
                    }
                    className="max-w-xs px-2 py-1 text-xs font-normal"
                    style={{
                      backgroundColor: 'var(--wz-bg)',
                      color: 'var(--wz-text)',
                      border: '1px solid var(--wz-border)',
                      borderRadius: 'var(--wz-radius)',
                    }}
                  >
                    <option value="">{ownRepoName(project.repo)}</option>
                    {repos.map((r) => (
                      <option key={r.name} value={r.name}>
                        {r.name}
                      </option>
                    ))}
                  </select>
                ) : (
                  <span id="card-panel-repo" className="font-medium" style={{ overflowWrap: 'anywhere' }}>
                    {card.repo ?? ownRepoName(project.repo)}
                  </span>
                )}
              </div>
            ) : null}

            <section className="flex flex-col gap-1.5">
              <h3
                className="text-xs font-semibold uppercase"
                style={{ color: 'var(--wz-text-muted)' }}
              >
                {t('panel.description')}
              </h3>
              {card.description.trim() ? (
                <MarkdownText text={card.description} />
              ) : (
                <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                  {t('panel.noDescription')}
                </p>
              )}
            </section>
          </>
        )}

        <Changes card={card.id} actor={actor} working={runs.some((run) => run.ended_at == null)} />

        <section className="flex flex-wrap items-center gap-2">
          {canValidate && awaitingValidation ? (
            <button
              type="button"
              data-validate="first"
              onClick={() =>
                void runAction(() =>
                  moveCard.mutateAsync({ id: card.id, body: { to: 'done' } }),
                )
              }
              className="cursor-pointer px-3 py-1.5 text-xs font-semibold"
              style={{
                backgroundColor: 'var(--wz-success)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('panel.validate')}
            </button>
          ) : null}

          {canReopen ? (
            <button
              type="button"
              onClick={() =>
                void runAction(() =>
                  moveCard.mutateAsync({ id: card.id, body: { to: 'in_progress' } }),
                )
              }
              className="cursor-pointer px-2.5 py-1.5 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-warning-soft)',
                color: 'var(--wz-warning)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('panel.reopen')}
            </button>
          ) : null}

          {canTake ? (
            <button
              type="button"
              onClick={() => void runAction(() => takeCard.mutateAsync(card.id))}
              className="cursor-pointer px-2.5 py-1.5 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('panel.take')}
            </button>
          ) : null}

          {canRelaunch ? (
            <button
              type="button"
              onClick={() => void runAction(() => relaunchCard.mutateAsync(card.id))}
              className="cursor-pointer px-2.5 py-1.5 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('panel.relaunch')}
            </button>
          ) : null}

          {canAskGesture ? (
            <button
              type="button"
              onClick={() => setShowGestureDialog(true)}
              className="cursor-pointer px-2.5 py-1.5 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('panel.askGesture')}
            </button>
          ) : null}

          {canFreeze ? (
            <button
              type="button"
              onClick={() => setShowFreezeForm((v) => !v)}
              className="cursor-pointer px-2.5 py-1.5 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('panel.freeze')}
            </button>
          ) : null}

          {canArchive ? (
            <button
              type="button"
              onClick={() => void runAction(() => archiveCard.mutateAsync(card.id))}
              className="cursor-pointer px-2.5 py-1.5 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text-muted)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('panel.archive')}
            </button>
          ) : null}

          {canValidate && !awaitingValidation ? (
            <button
              type="button"
              data-validate="second"
              onClick={() => setConfirmValidate(true)}
              className="cursor-pointer px-2.5 py-1.5 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-surface-muted)',
                color: 'var(--wz-text)',
                borderRadius: 'var(--wz-radius)',
              }}
            >
              {t('panel.validate')}
            </button>
          ) : null}

          {moveTargets.length > 0 ? (
            <label className="ml-auto flex items-center gap-1.5 text-xs">
              <span style={{ color: 'var(--wz-text-muted)' }}>{t('panel.moveTo')}</span>
              <select
                aria-label={t('panel.moveTo')}
                value=""
                onChange={(e) => {
                  const target = e.target.value as Status;
                  if (target) {
                    void runAction(() =>
                      moveCard.mutateAsync({ id: card.id, body: { to: target } }),
                    );
                  }
                }}
                className="px-2 py-1 text-xs"
                style={{
                  backgroundColor: 'var(--wz-bg)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                <option value="">{t(`status.${card.status}`)}</option>
                {moveTargets.map((s) => (
                  <option key={s} value={s}>
                    {t(`status.${s}`)}
                  </option>
                ))}
              </select>
            </label>
          ) : null}
        </section>

        {confirmValidate && canValidate && !awaitingValidation ? (
          <section
            data-panel-validate="confirm"
            className="flex flex-col gap-2 p-3 text-xs"
            style={{
              backgroundColor: 'var(--wz-surface-muted)',
              border: '1px solid var(--wz-border)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            <p style={{ color: 'var(--wz-text)' }}>{whatIsMissing()}</p>
            <p style={{ color: 'var(--wz-text-muted)' }}>{t('panel.validateConfirm')}</p>
            <div className="flex gap-2">
              <button
                type="button"
                onClick={() => {
                  setConfirmValidate(false);
                  void runAction(() => moveCard.mutateAsync({ id: card.id, body: { to: 'done' } }));
                }}
                className="cursor-pointer px-2.5 py-1 text-xs font-medium"
                style={{
                  backgroundColor: 'var(--wz-warning)',
                  color: 'var(--wz-text-inverse)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t('panel.validateAnyway')}
              </button>
              <button
                type="button"
                onClick={() => setConfirmValidate(false)}
                className="cursor-pointer px-2.5 py-1 text-xs"
                style={{
                  backgroundColor: 'var(--wz-surface)',
                  color: 'var(--wz-text)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t('panel.cancel')}
              </button>
            </div>
          </section>
        ) : null}

        {showFreezeForm && canFreeze ? (
          <form
            onSubmit={(e) => void handleFreeze(e)}
            className="flex gap-2 p-3"
            style={{
              backgroundColor: 'var(--wz-surface-muted)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            <input
              type="text"
              required
              value={freezeReason}
              onChange={(e) => setFreezeReason(e.target.value)}
              placeholder={t('panel.freezeReasonPlaceholder')}
              className="min-w-0 flex-1 px-2.5 py-1 text-xs"
              style={{
                backgroundColor: 'var(--wz-surface)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius-sm)',
              }}
            />
            <button
              type="submit"
              className="cursor-pointer px-3 py-1 text-xs font-medium"
              style={{
                backgroundColor: 'var(--wz-warning)',
                color: 'var(--wz-text-inverse)',
                borderRadius: 'var(--wz-radius-sm)',
              }}
            >
              {t('panel.freeze')}
            </button>
          </form>
        ) : null}

        {canTriageProposal ? (
          <section
            className="flex flex-col gap-2 p-3"
            style={{
              backgroundColor: 'var(--wz-accent-soft)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            <h3 className="text-xs font-semibold">{t('panel.proposalHeading')}</h3>
            <input
              type="text"
              value={proposalNote}
              onChange={(e) => setProposalNote(e.target.value)}
              placeholder={t('panel.proposalNotePlaceholder')}
              className="px-2.5 py-1 text-xs"
              style={{
                backgroundColor: 'var(--wz-surface)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius-sm)',
              }}
            />
            <div className="flex gap-2">
              <button
                type="button"
                onClick={() =>
                  void runAction(() =>
                    triageProposal.mutateAsync({
                      id: card.id,
                      body: { accept: true, note: proposalNote.trim() || undefined },
                    }),
                  )
                }
                className="cursor-pointer px-2.5 py-1 text-xs font-medium"
                style={{
                  backgroundColor: 'var(--wz-success)',
                  color: 'var(--wz-text-inverse)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t('panel.acceptProposal')}
              </button>
              <button
                type="button"
                onClick={() =>
                  void runAction(() =>
                    triageProposal.mutateAsync({
                      id: card.id,
                      body: { accept: false, note: proposalNote.trim() || undefined },
                    }),
                  )
                }
                className="cursor-pointer px-2.5 py-1 text-xs font-medium"
                style={{
                  backgroundColor: 'var(--wz-danger)',
                  color: 'var(--wz-text-inverse)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t('panel.dismissProposal')}
              </button>
            </div>
          </section>
        ) : null}

        {canReview ? (
          <section
            className="flex flex-col gap-2 p-3"
            style={{
              backgroundColor: 'var(--wz-surface-muted)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            <h3 className="text-xs font-semibold">{t('panel.reviewHeading')}</h3>
            <textarea
              rows={2}
              value={reviewComment}
              onChange={(e) => setReviewComment(e.target.value)}
              placeholder={t('panel.reviewCommentPlaceholder')}
              className="px-2.5 py-1 text-xs"
              style={{
                backgroundColor: 'var(--wz-surface)',
                color: 'var(--wz-text)',
                border: '1px solid var(--wz-border)',
                borderRadius: 'var(--wz-radius-sm)',
              }}
            />
            <div className="flex gap-2">
              <button
                type="button"
                onClick={() =>
                  void runAction(async () => {
                    await reviewCard.mutateAsync({
                      id: card.id,
                      body: { verdict: 'approve', comment: reviewComment.trim() || undefined },
                    });
                    setReviewComment('');
                  })
                }
                className="cursor-pointer px-2.5 py-1 text-xs font-medium"
                style={{
                  backgroundColor: 'var(--wz-success)',
                  color: 'var(--wz-text-inverse)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t('panel.approve')}
              </button>
              <button
                type="button"
                onClick={() =>
                  void runAction(async () => {
                    await reviewCard.mutateAsync({
                      id: card.id,
                      body: { verdict: 'changes', comment: reviewComment.trim() || undefined },
                    });
                    setReviewComment('');
                  })
                }
                className="cursor-pointer px-2.5 py-1 text-xs font-medium"
                style={{
                  backgroundColor: 'var(--wz-warning)',
                  color: 'var(--wz-text-inverse)',
                  borderRadius: 'var(--wz-radius-sm)',
                }}
              >
                {t('panel.requestChanges')}
              </button>
            </div>
          </section>
        ) : null}

        {card.sub_cards.length > 0 ? (
          <section className="flex flex-col gap-1.5">
            <h3
              className="text-xs font-semibold uppercase"
              style={{ color: 'var(--wz-text-muted)' }}
            >
              {t('panel.subCards')}
            </h3>
            <ul className="flex flex-col gap-1">
              {card.sub_cards.map((sub) => (
                <li key={sub.id}>
                  <button
                    type="button"
                    onClick={() => onSelectCard(sub.id)}
                    className="flex w-full min-w-0 cursor-pointer items-center justify-between gap-2 px-2.5 py-1.5 text-left text-xs hover:underline"
                    style={{
                      backgroundColor: 'var(--wz-surface-muted)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  >
                    <span
                      className="min-w-0 flex-1 break-words"
                      style={{ overflowWrap: 'anywhere' }}
                    >
                      <span className="mr-1.5 font-mono" style={{ color: 'var(--wz-text-muted)' }}>
                        {t('card.idPrefix', { id: sub.id })}
                      </span>
                      {sub.title}
                    </span>
                    <span className="shrink-0" style={{ color: 'var(--wz-text-muted)' }}>
                      {t(`status.${sub.status}`)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </section>
        ) : null}

        {frozenByRequest ? null : requestsSection}

        {project ? <CardDeliverables project={project.slug} card={card.id} /> : null}

        <section className="flex flex-col gap-2">
          <h3 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
            {t('panel.runs')}
          </h3>
          <RunList
            runs={runs}
            actor={actor}
            onStopRun={(runId) => runAction(() => stopRun.mutateAsync(runId))}
            onMessageRun={(runId, text) =>
              runAction(() => messageRun.mutateAsync({ runId, body: { text } }))
            }
          />
        </section>

        <section className="flex flex-col gap-2">
          <h3 className="text-xs font-semibold uppercase" style={{ color: 'var(--wz-text-muted)' }}>
            {t('panel.comments', { count: comments.length })}
          </h3>

          {comments.length === 0 ? (
            <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
              {t('panel.noComments')}
            </p>
          ) : (
            <ul className="flex flex-col gap-2">
              {comments.map((comment) => (
                <li
                  key={comment.id}
                  className="flex flex-col gap-1 p-2.5 text-xs"
                  style={{
                    backgroundColor: 'var(--wz-surface-muted)',
                    border: '1px solid var(--wz-border)',
                    borderRadius: 'var(--wz-radius)',
                  }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-semibold" style={{ color: 'var(--wz-text)' }}>
                      {actorName(comment.author)}
                    </span>
                    <span style={{ color: 'var(--wz-text-muted)' }}>
                      {formatShortTime(comment.created_at)}
                    </span>
                  </div>
                  <div className="wz-comment">
                    <MarkdownText text={commentText(comment.author, comment.body)} />
                  </div>
                </li>
              ))}
            </ul>
          )}

          {canComment ? (
            <form onSubmit={(e) => void handleComment(e)} className="flex flex-col gap-2">
              <textarea
                rows={2}
                value={commentBody}
                onChange={(e) => setCommentBody(e.target.value)}
                placeholder={t('panel.commentPlaceholder')}
                className="px-2.5 py-1.5 text-sm"
                style={{
                  backgroundColor: 'var(--wz-bg)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              />
              <div className="flex justify-end">
                <button
                  type="submit"
                  className="cursor-pointer px-3 py-1 text-xs font-medium"
                  style={{
                    backgroundColor: 'var(--wz-accent)',
                    color: 'var(--wz-text-inverse)',
                    borderRadius: 'var(--wz-radius)',
                  }}
                >
                  {t('panel.postComment')}
                </button>
              </div>
            </form>
          ) : null}
        </section>

        {showGestureDialog && canAskGesture ? (
          <GestureDialog card={card.id} onClose={() => setShowGestureDialog(false)} />
        ) : null}
      </aside>
    </div>
  );
}
