import { useCallback, useMemo, useState } from 'react';
import { useSearchParams } from 'react-router';
import { ApiError } from '../api/client';
import {
  useActiveRuns,
  useCard,
  useCards,
  useCreateCard,
  useDispatcher,
  useMoveCard,
  useProjects,
  useResumeHarness,
  useRoles,
} from '../api/hooks';
import type { Actor, Card, Run, Status } from '../api/types';
import { CardPanel } from '../components/CardPanel';
import { Column } from '../components/Column';
import { NewCardDialog } from '../components/NewCardDialog';
import { StatusBar } from '../components/StatusBar';
import { Toast, type ToastMessage } from '../components/Toast';
import { t } from '../i18n';

interface BoardProps {
  actor: Actor;
}

const COLUMNS: Status[] = ['backlog', 'todo', 'in_progress', 'review', 'done'];

interface PendingMove {
  cardId: number;
  to: Status;
  position?: number;
}

export function Board({ actor }: BoardProps) {
  const { data: projects = [] } = useProjects();
  const { data: roles = [] } = useRoles();
  const { data: dispatcher } = useDispatcher();
  const { data: activeRuns = [] } = useActiveRuns();

  const [selectedSlug, setSelectedSlug] = useState<string>('');
  const activeProjectSlug = useMemo(() => {
    if (selectedSlug && projects.some((p) => p.slug === selectedSlug)) {
      return selectedSlug;
    }
    return projects[0]?.slug ?? '';
  }, [projects, selectedSlug]);

  const {
    data: cards = [],
    isLoading: cardsLoading,
    error: cardsError,
  } = useCards(activeProjectSlug || undefined);

  const createCard = useCreateCard();
  const moveCard = useMoveCard();
  const resumeHarness = useResumeHarness();

  // The address names the open card: `/board?card=<id>`. Closing the panel removes the parameter.
  const [searchParams, setSearchParams] = useSearchParams();
  const cardParam = searchParams.get('card');
  const cardNumber = cardParam !== null && /^\d+$/.test(cardParam) ? Number(cardParam) : null;
  const cardLookup = useCard(cardNumber);
  const cardMissing =
    cardParam !== null &&
    (cardNumber === null ||
      (cardLookup.error instanceof ApiError && cardLookup.error.status === 404));
  const selectedCardId = cardMissing ? null : cardNumber;
  const setSelectedCardId = useCallback(
    (id: number | null) => {
      setSearchParams(
        (current) => {
          const next = new URLSearchParams(current);
          if (id === null) next.delete('card');
          else next.set('card', String(id));
          return next;
        },
        { replace: id === null },
      );
    },
    [setSearchParams],
  );
  const [newCardOpen, setNewCardOpen] = useState(false);
  const [pendingMove, setPendingMove] = useState<PendingMove | null>(null);
  const [resumingId, setResumingId] = useState<string | null>(null);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);

  const pushToast = useCallback((text: string, tone: 'error' | 'info' = 'error') => {
    const id = Date.now() + Math.floor(Math.random() * 1000);
    setToasts((prev) => [...prev, { id, text, tone }]);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const displayedCards = useMemo(() => {
    if (!pendingMove) return cards;
    return cards.map((card) =>
      card.id === pendingMove.cardId
        ? {
            ...card,
            status: pendingMove.to,
            position: pendingMove.position ?? card.position,
          }
        : card,
    );
  }, [cards, pendingMove]);

  const cardsByColumn = useMemo(() => {
    const map = new Map<Status, Card[]>();
    for (const status of COLUMNS) {
      map.set(status, []);
    }
    for (const card of displayedCards) {
      map.get(card.status)?.push(card);
    }
    return map;
  }, [displayedCards]);

  const activeRunsByCard = useMemo(() => {
    const map = new Map<number, Run>();
    for (const run of activeRuns) {
      map.set(run.card_id, run);
    }
    return map;
  }, [activeRuns]);

  const handleMoveCard = useCallback(
    async (cardId: number, to: Status, position?: number) => {
      setPendingMove({ cardId, to, position });
      try {
        await moveCard.mutateAsync({ id: cardId, body: { to, position } });
      } catch (err) {
        const message =
          err instanceof ApiError
            ? err.message
            : err instanceof Error
              ? err.message
              : String(err);
        pushToast(message, 'error');
      } finally {
        setPendingMove(null);
      }
    },
    [moveCard, pushToast],
  );

  const handleResumeHarness = useCallback(
    async (id: string) => {
      setResumingId(id);
      try {
        await resumeHarness.mutateAsync(id);
      } catch (err) {
        if (err instanceof ApiError || err instanceof Error) {
          pushToast(err.message, 'error');
        }
      } finally {
        setResumingId(null);
      }
    },
    [pushToast, resumeHarness],
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
        <div className="flex flex-wrap items-center gap-3">
          {projects.length > 0 ? (
            <label className="flex items-center gap-2 text-xs font-medium">
              <span style={{ color: 'var(--wz-text-muted)' }}>{t('board.projectLabel')}</span>
              <select
                aria-label={t('board.projectLabel')}
                value={activeProjectSlug}
                onChange={(e) => setSelectedSlug(e.target.value)}
                className="px-2.5 py-1 text-sm font-normal"
                style={{
                  backgroundColor: 'var(--wz-surface)',
                  color: 'var(--wz-text)',
                  border: '1px solid var(--wz-border)',
                  borderRadius: 'var(--wz-radius)',
                }}
              >
                {projects.map((project) => (
                  <option key={project.id} value={project.slug}>
                    {project.name}
                  </option>
                ))}
              </select>
            </label>
          ) : (
            <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
              {t('board.noProjects')}
            </p>
          )}
        </div>

        {activeProjectSlug ? (
          <button
            type="button"
            onClick={() => setNewCardOpen(true)}
            className="cursor-pointer px-3 py-1.5 text-xs font-semibold"
            style={{
              backgroundColor: 'var(--wz-accent)',
              color: 'var(--wz-text-inverse)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            {t('board.newCard')}
          </button>
        ) : null}
      </div>

      <main data-page="board" className="flex-1 px-4 pb-4">
        {cardMissing ? (
          <p role="status" className="pb-2 text-sm" style={{ color: 'var(--wz-danger)' }}>
            {t('board.cardNotFound', { id: cardParam ?? '' })}
          </p>
        ) : null}
        {cardsError ? (
          <p className="text-sm" style={{ color: 'var(--wz-danger)' }}>
            {t('board.loadError', {
              message:
                cardsError instanceof Error ? cardsError.message : String(cardsError),
            })}
          </p>
        ) : cardsLoading && cards.length === 0 ? (
          <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
            {t('board.loading')}
          </p>
        ) : (
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-5">
            {COLUMNS.map((status) => (
              <Column
                key={status}
                status={status}
                cards={cardsByColumn.get(status) ?? []}
                activeRunsByCard={activeRunsByCard}
                onSelectCard={setSelectedCardId}
                onMoveCard={(cardId, to, position) => void handleMoveCard(cardId, to, position)}
              />
            ))}
          </div>
        )}
      </main>

      <StatusBar
        status={dispatcher}
        actor={actor}
        onResumeHarness={(id) => void handleResumeHarness(id)}
        resumingId={resumingId}
      />

      {selectedCardId !== null ? (
        <CardPanel
          cardId={selectedCardId}
          actor={actor}
          roles={roles}
          onClose={() => setSelectedCardId(null)}
          onSelectCard={setSelectedCardId}
          onError={(msg) => pushToast(msg, 'error')}
        />
      ) : null}

      <NewCardDialog
        open={newCardOpen}
        projectSlug={activeProjectSlug}
        actor={actor}
        roles={roles}
        onClose={() => setNewCardOpen(false)}
        onCreate={async (body) => {
          try {
            await createCard.mutateAsync(body);
          } catch (err) {
            if (err instanceof ApiError || err instanceof Error) {
              pushToast(err.message, 'error');
            }
            throw err;
          }
        }}
      />

      <Toast messages={toasts} onDismiss={dismissToast} />
    </div>
  );
}
