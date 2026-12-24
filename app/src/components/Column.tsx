import { useState, type DragEvent } from 'react';
import { useCardWhy } from '../api/hooks';
import type { Card, CardListed, Run, Status } from '../api/types';
import { t } from '../i18n';
import { CardTile, webAddress, type CardTileProps } from './CardTile';

function CardTileItem({ card, ...rest }: Omit<CardTileProps, 'card'> & { card: CardListed }) {
  const waits = Boolean(webAddress(card.pull_request)) && card.status === 'done' && card.merged_at == null;
  const why = useCardWhy(waits ? card.id : null);
  const conflict =
    why.data?.why.code === 'awaiting_pull_request' && why.data.why.reason?.code === 'conflict';
  return <CardTile card={card} stopped={card.stopped} pullRequestConflict={conflict} {...rest} />;
}

interface ColumnProps {
  status: Status;
  cards: CardListed[];
  activeRunsByCard: Map<number, Run>;
  onSelectCard: (cardId: number) => void;
  onMoveCard: (cardId: number, to: Status, position?: number) => void;
}

export function computeDropPosition(cardsInColumn: Card[], targetIndex: number, draggedId: number): number | undefined {
  const others = cardsInColumn.filter((c) => c.id !== draggedId);
  if (others.length === 0) return undefined;
  if (targetIndex <= 0) {
    return others[0].position > 0 ? others[0].position / 2 : others[0].position - 1024;
  }
  if (targetIndex >= others.length) {
    return others[others.length - 1].position + 1024;
  }
  return (others[targetIndex - 1].position + others[targetIndex].position) / 2;
}

export function Column({ status, cards, activeRunsByCard, onSelectCard, onMoveCard }: ColumnProps) {
  const [dragOver, setDragOver] = useState(false);

  const ordered = [...cards].sort((a, b) => a.position - b.position || a.id - b.id);

  const handleDragOver = (e: DragEvent<HTMLElement>) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
    if (!dragOver) setDragOver(true);
  };

  const handleDragLeave = () => {
    setDragOver(false);
  };

  const handleDropOnColumn = (e: DragEvent<HTMLElement>) => {
    e.preventDefault();
    setDragOver(false);
    const raw = e.dataTransfer.getData('text/plain');
    const cardId = Number(raw);
    if (!Number.isFinite(cardId) || cardId <= 0) return;
    const position = computeDropPosition(ordered, ordered.length, cardId);
    onMoveCard(cardId, status, position);
  };

  const handleDropOnCard = (e: DragEvent<HTMLDivElement>, index: number) => {
    e.preventDefault();
    e.stopPropagation();
    setDragOver(false);
    const raw = e.dataTransfer.getData('text/plain');
    const cardId = Number(raw);
    if (!Number.isFinite(cardId) || cardId <= 0) return;
    const position = computeDropPosition(ordered, index, cardId);
    onMoveCard(cardId, status, position);
  };

  const handleDragStart = (e: DragEvent<HTMLDivElement>, card: Card) => {
    e.dataTransfer.setData('text/plain', String(card.id));
    e.dataTransfer.effectAllowed = 'move';
  };

  return (
    <section
      data-column={status}
      aria-label={t(`status.${status}`)}
      onDragOver={handleDragOver}
      onDragLeave={handleDragLeave}
      onDrop={handleDropOnColumn}
      // Stacked, an empty column takes its title's room and a line; side by side, all keep one height.
      className={`flex min-w-0 flex-col gap-2 p-2.5 transition-colors ${ordered.length === 0 ? 'lg:min-h-48' : 'min-h-48'}`}
      style={{
        backgroundColor: dragOver ? 'var(--wz-accent-soft)' : 'var(--wz-surface-muted)',
        border: `1px solid ${dragOver ? 'var(--wz-accent)' : 'var(--wz-border)'}`,
        borderRadius: 'var(--wz-radius-lg)',
      }}
    >
      <header className="flex items-center justify-between gap-2 px-1">
        <h2 className="text-sm font-semibold" style={{ color: 'var(--wz-text)' }}>
          {t(`status.${status}`)}
        </h2>
        <span
          className="px-1.5 py-0.5 font-mono text-xs"
          style={{
            backgroundColor: 'var(--wz-surface)',
            color: 'var(--wz-text-muted)',
            borderRadius: 'var(--wz-radius-sm)',
          }}
        >
          {ordered.length}
        </span>
      </header>

      <div className="flex flex-1 flex-col gap-2">
        {ordered.length === 0 ? (
          <p
            className="py-1 text-center text-xs lg:py-6"
            style={{ color: 'var(--wz-text-muted)' }}
          >
            {dragOver ? t('board.dropHere') : t('board.emptyColumn')}
          </p>
        ) : (
          ordered.map((card, index) => (
            <div
              key={card.id}
              onDragOver={(e) => {
                e.preventDefault();
                e.dataTransfer.dropEffect = 'move';
              }}
              onDrop={(e) => handleDropOnCard(e, index)}
            >
              <CardTileItem
                card={card}
                runningRun={activeRunsByCard.get(card.id) ?? null}
                onSelect={onSelectCard}
                onDragStart={handleDragStart}
                onDragEnd={() => setDragOver(false)}
              />
            </div>
          ))
        )}
      </div>
    </section>
  );
}
