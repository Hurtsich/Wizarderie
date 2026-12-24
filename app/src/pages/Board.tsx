import { useCallback, useEffect, useMemo, useState } from 'react';
import { useSearchParams } from 'react-router';
import { ApiError } from '../api/client';
import {
  useActiveRuns,
  useAllCards,
  useCard,
  useCreateCard,
  useDispatcher,
  useMoveCard,
  useMyCards,
  useProjects,
  useResumeHarness,
  useRoles,
} from '../api/hooks';
import type { Actor, Card, CardListed, Run, Status } from '../api/types';
import { Lane } from '../components/board/Lane';
import { foldedLanes, lanesOf, setFolded } from '../components/board/lanes';
import { CardPanel } from '../components/CardPanel';
import { ProjectLabelContext } from '../components/CardTile';
import { Column } from '../components/Column';
import { NewCardDialog } from '../components/NewCardDialog';
import { StatusBar } from '../components/StatusBar';
import { Toast, type ToastMessage } from '../components/Toast';
import { t } from '../i18n';

interface BoardProps {
  actor: Actor;
  /** `project`: the projects' lanes (the board); `mine`: the user's cards of every project. */
  scope?: 'project' | 'mine';
}

/** What a scope gives the board to show: the cards, whether they load, what failed. */
interface Shown {
  cards: CardListed[];
  loading: boolean;
  error: unknown;
}

const COLUMNS: Status[] = ['backlog', 'todo', 'in_progress', 'review', 'done'];

interface PendingMove {
  cardId: number;
  to: Status;
  position?: number;
}

/** The board takes the cards it shows from its scope; everything else is the same page. */
export function Board({ actor, scope = 'project' }: BoardProps) {
  return scope === 'mine' ? <MineBoard actor={actor} /> : <ProjectBoard actor={actor} />;
}

function MineBoard({ actor }: { actor: Actor }) {
  const mine = useMyCards();
  return (
    <BoardView
      actor={actor}
      scope="mine"
      shown={{
        cards: mine.data ?? [],
        loading: mine.isLoading,
        error: mine.error,
      }}
    />
  );
}

function ProjectBoard({ actor }: { actor: Actor }) {
  const all = useAllCards();
  return (
    <BoardView
      actor={actor}
      scope="project"
      shown={{
        cards: all.data ?? [],
        loading: all.isLoading,
        error: all.error,
      }}
    />
  );
}

interface BoardViewProps {
  actor: Actor;
  scope: 'project' | 'mine';
  shown: Shown;
}

function BoardView({ actor, scope, shown }: BoardViewProps) {
  const { data: projects = [] } = useProjects();
  const { data: roles = [] } = useRoles();
  const { data: dispatcher } = useDispatcher();
  const { data: activeRuns = [] } = useActiveRuns();

  const { cards, loading: cardsLoading, error: cardsError } = shown;

  // On the user's board a tile names its project when it is not the first one's.
  const projectLabel = useMemo(() => {
    if (scope !== 'mine' || projects.length === 0) return null;
    const names = new Map(projects.map((p) => [p.id, p.name]));
    const first = projects[0].id;
    return (card: Card) =>
      card.project_id === first ? null : (names.get(card.project_id) ?? null);
  }, [scope, projects]);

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

  const [newCardProject, setNewCardProject] = useState<{ slug: string; name: string; repo: string } | null>(null);
  const [pendingMove, setPendingMove] = useState<PendingMove | null>(null);
  const [resumingId, setResumingId] = useState<string | null>(null);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [foldedIds, setFoldedIds] = useState<Set<number>>(() => foldedLanes());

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

  const lanes = useMemo(
    () => (scope === 'project' ? lanesOf(projects, displayedCards) : []),
    [scope, projects, displayedCards],
  );
  const multiLane = scope === 'project' && lanes.length > 1;
  const singleLane = scope === 'project' && lanes.length === 1 ? lanes[0] : null;

  const laneParam = searchParams.get('lane');
  const laneTargetId = useMemo(
    () => (laneParam ? (lanes.find((p) => p.slug === laneParam)?.id ?? null) : null),
    [laneParam, lanes],
  );
  const cardTargetProjectId = useMemo(() => {
    if (selectedCardId === null) return null;
    return (
      cardLookup.data?.project_id ??
      cards.find((c) => c.id === selectedCardId)?.project_id ??
      null
    );
  }, [selectedCardId, cardLookup.data, cards]);

  useEffect(() => {
    const toOpen = [laneTargetId, cardTargetProjectId].filter(
      (id): id is number => id !== null,
    );
    if (toOpen.length === 0) return;
    let changed = false;
    for (const id of toOpen) {
      if (foldedLanes().has(id)) {
        setFolded(id, false);
        changed = true;
      }
    }
    if (changed) setFoldedIds(foldedLanes());
  }, [laneTargetId, cardTargetProjectId]);

  const handleToggleFold = useCallback((projectId: number) => {
    const next = !foldedLanes().has(projectId);
    setFolded(projectId, next);
    setFoldedIds(foldedLanes());
  }, []);

  const cardsByColumn = useMemo(() => {
    const map = new Map<Status, CardListed[]>();
    for (const status of COLUMNS) {
      map.set(status, []);
    }
    const sourceCards =
      scope === 'project'
        ? singleLane
          ? displayedCards.filter((c) => c.project_id === singleLane.id)
          : []
        : displayedCards;
    for (const card of sourceCards) {
      map.get(card.status)?.push(card);
    }
    return map;
  }, [scope, singleLane, displayedCards]);

  const cardsByLane = useMemo(() => {
    const map = new Map<number, CardListed[]>();
    for (const lane of lanes) {
      map.set(lane.id, []);
    }
    for (const card of displayedCards) {
      map.get(card.project_id)?.push(card);
    }
    return map;
  }, [lanes, displayedCards]);

  const boardCountsByColumn = useMemo(() => {
    const counts = new Map<Status, number>();
    for (const status of COLUMNS) {
      counts.set(status, 0);
    }
    const laneIds = new Set(lanes.map((l) => l.id));
    for (const card of displayedCards) {
      if (laneIds.has(card.project_id)) {
        counts.set(card.status, (counts.get(card.status) ?? 0) + 1);
      }
    }
    return counts;
  }, [lanes, displayedCards]);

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
          err instanceof ApiError ? err.message : err instanceof Error ? err.message : String(err);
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

  const showTopBar =
    scope === 'project' && (projects.length === 0 || lanes.length === 0 || singleLane !== null);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {showTopBar ? (
        <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
          <div className="flex flex-wrap items-center gap-3">
            {projects.length === 0 ? (
              <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                {t('board.noProjects')}
              </p>
            ) : lanes.length === 0 ? (
              <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                {t('lanes.none')}
              </p>
            ) : null}
          </div>

          {singleLane ? (
            <button
              type="button"
              onClick={() => setNewCardProject({ slug: singleLane.slug, name: singleLane.name, repo: singleLane.repo })}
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
      ) : null}

      <main
        data-page={scope === 'mine' ? 'mine' : 'board'}
        className={`flex-1 px-4 pb-4 ${!showTopBar && scope === 'project' ? 'pt-3' : ''}`}
      >
        {scope === 'mine' ? <h2 className="py-3 text-lg font-semibold">{t('nav.mine')}</h2> : null}
        <ProjectLabelContext.Provider value={projectLabel}>
          {cardMissing ? (
            <p role="status" className="pb-2 text-sm" style={{ color: 'var(--wz-danger)' }}>
              {t('board.cardNotFound', { id: cardParam ?? '' })}
            </p>
          ) : null}
          {cardsError ? (
            <p className="text-sm" style={{ color: 'var(--wz-danger)' }}>
              {t('board.loadError', {
                message: cardsError instanceof Error ? cardsError.message : String(cardsError),
              })}
            </p>
          ) : cardsLoading && cards.length === 0 ? (
            <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
              {t('board.loading')}
            </p>
          ) : multiLane ? (
            <div className="flex flex-col gap-3">
              <div
                data-board-header=""
                className="hidden grid-cols-5 gap-3 px-2.5 lg:grid"
              >
                {COLUMNS.map((status) => (
                  <div
                    key={status}
                    data-board-column-header={status}
                    className="flex items-center justify-between gap-2 px-1"
                  >
                    <h2 className="text-sm font-semibold" style={{ color: 'var(--wz-text)' }}>
                      {t(`status.${status}`)}
                    </h2>
                    <span
                      data-board-column-count={status}
                      className="px-1.5 py-0.5 font-mono text-xs"
                      style={{
                        backgroundColor: 'var(--wz-surface)',
                        color: 'var(--wz-text-muted)',
                        borderRadius: 'var(--wz-radius-sm)',
                      }}
                    >
                      {boardCountsByColumn.get(status) ?? 0}
                    </span>
                  </div>
                ))}
              </div>

              {lanes.map((lane) => (
                <Lane
                  key={lane.id}
                  project={lane}
                  cards={cardsByLane.get(lane.id) ?? []}
                  activeRunsByCard={activeRunsByCard}
                  folded={foldedIds.has(lane.id)}
                  onToggleFold={() => handleToggleFold(lane.id)}
                  onNewCard={() => setNewCardProject({ slug: lane.slug, name: lane.name, repo: lane.repo })}
                  onSelectCard={setSelectedCardId}
                  onMoveCard={(cardId, to, position) => void handleMoveCard(cardId, to, position)}
                />
              ))}
            </div>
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
        </ProjectLabelContext.Provider>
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
        open={newCardProject !== null}
        projectSlug={newCardProject?.slug ?? ''}
        projectName={newCardProject?.name}
        projectRepo={newCardProject?.repo}
        actor={actor}
        roles={roles}
        onClose={() => setNewCardProject(null)}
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
