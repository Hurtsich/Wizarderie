import { useMemo } from 'react';
import type { CardListed, Project, Run, Status } from '../../api/types';
import { Column } from '../Column';
import { LaneHeader } from './LaneHeader';

const COLUMNS: Status[] = ['backlog', 'todo', 'in_progress', 'review', 'done'];

interface LaneProps {
  project: Project;
  cards: CardListed[];
  activeRunsByCard: Map<number, Run>;
  folded: boolean;
  onToggleFold: () => void;
  onNewCard: () => void;
  onSelectCard: (cardId: number) => void;
  onMoveCard: (cardId: number, to: Status, position?: number) => void;
}

export function Lane({
  project,
  cards,
  activeRunsByCard,
  folded,
  onToggleFold,
  onNewCard,
  onSelectCard,
  onMoveCard,
}: LaneProps) {
  const openCount = useMemo(
    () => cards.filter((c) => !c.archived_at && c.status !== 'done').length,
    [cards],
  );

  const cardsByColumn = useMemo(() => {
    const map = new Map<Status, CardListed[]>();
    for (const status of COLUMNS) {
      map.set(status, []);
    }
    for (const card of cards) {
      map.get(card.status)?.push(card);
    }
    return map;
  }, [cards]);

  const cardIds = useMemo(() => new Set(cards.map((c) => c.id)), [cards]);

  return (
    <section
      data-component="lane"
      data-lane={project.slug}
      aria-label={project.name}
      className="flex min-w-0 flex-col gap-2.5 p-2.5"
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius-lg)',
      }}
    >
      <LaneHeader
        project={project}
        openCount={openCount}
        folded={folded}
        onToggleFold={onToggleFold}
        onNewCard={onNewCard}
      />

      {!folded ? (
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-5 lg:[&_[data-column]>header]:hidden">
          {COLUMNS.map((status) => (
            <Column
              key={status}
              status={status}
              cards={cardsByColumn.get(status) ?? []}
              activeRunsByCard={activeRunsByCard}
              onSelectCard={onSelectCard}
              onMoveCard={(cardId, to, position) => {
                // A card belongs to one project and never crosses into another lane.
                if (!cardIds.has(cardId)) return;
                onMoveCard(cardId, to, position);
              }}
            />
          ))}
        </div>
      ) : null}
    </section>
  );
}
