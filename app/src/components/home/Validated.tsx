import { useCallback, useRef } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Link } from 'react-router';
import { queryKeys, useCard, useCardRuns, useCardWhy, useMoveCard } from '../../api/hooks';
import type { Actor, CardDetail, Run, WhyResponse } from '../../api/types';
import { t } from '../../i18n';
import { whyText } from '../whyText';

export interface Validation {
  id: number;
  title: string;
  /** The move is not answered yet. */
  pending: boolean;
  /** What the server refused it for. */
  refused?: string;
}

/** Kept beside the board's reads, so that a way to the card and back finds the lines again. */
const KEY = ['validated-here'];

/** The validations asked from this page: what they are, and the way to ask one. */
export function useValidations() {
  const qc = useQueryClient();
  const move = useMoveCard();
  const focus = useRef<number | null>(null);
  const { data: list } = useQuery<Validation[]>({
    queryKey: KEY,
    queryFn: () => [],
    enabled: false,
    initialData: [],
  });

  const put = (next: Validation) =>
    qc.setQueryData<Validation[]>(KEY, (all = []) => [
      ...all.filter((v) => v.id !== next.id),
      next,
    ]);

  const validate = async (id: number, title: string) => {
    // The line that was pressed leaves the page: the focus goes to the line that follows the card.
    focus.current = id;
    put({ id, title, pending: true });
    try {
      await move.mutateAsync({ id, body: { to: 'done' } });
      // The line reads the card, why it waits and its runs: until they are read again they tell
      // the card as it was before the move, and the line would say that as news.
      await qc.invalidateQueries({ queryKey: queryKeys.card(id) });
      put({ id, title, pending: false });
    } catch (err) {
      put({ id, title, pending: false, refused: err instanceof Error ? err.message : String(err) });
    }
  };

  const takeFocus = useCallback((id: number, node: HTMLAnchorElement | null) => {
    if (node && focus.current === id) {
      focus.current = null;
      node.focus();
    }
  }, []);

  return { list, validate, takeFocus };
}

/** The last merge of the card, when it failed. */
function failedMerge(runs: Run[] | undefined): Run | undefined {
  const merges = (runs ?? []).filter((r) => r.kind === 'merge').sort((a, b) => a.id - b.id);
  const last = merges.at(-1);
  return last?.outcome === 'failed' ? last : undefined;
}

/** Where the validation is, as the server says it: never what the page supposes. */
function stateText(
  line: Validation,
  card: CardDetail | undefined,
  why: WhyResponse | undefined,
  runs: Run[] | undefined,
  viewer: Actor,
): string {
  if (line.refused) return t('home.validated.refused', { message: line.refused });
  if (line.pending || !card) return t('home.validated.sending');
  if (card.merged_sha) return t('home.validated.merged');
  if (card.status !== 'done') {
    // The card drops its cause once its author hands it over again: the failed merge keeps it.
    const cause = card.returned_cause ?? failedMerge(runs)?.cause;
    if (cause) return t('home.validated.returned', { cause: t(`cause.${cause}`) });
    if (!why) return t('home.validated.sending');
    return t('home.validated.left', { why: whyText(why.why, why.sentence, viewer) });
  }
  if (!why) return t('home.validated.sending');
  const reason = why.why;
  if ((reason.code === 'running' || reason.code === 'will_launch') && reason.kind === 'merge') {
    return t('home.validated.merging');
  }
  if (reason.code === 'merged' || reason.code === 'nothing_to_merge') {
    return whyText(reason, why.sentence, viewer);
  }
  // Not merged yet and not merging: what holds it, after the word that the gesture was taken.
  return t('home.validated.waiting', { why: whyText(reason, why.sentence, viewer) });
}

function Line({
  line,
  viewer,
  takeFocus,
}: {
  line: Validation;
  viewer: Actor;
  takeFocus: (id: number, node: HTMLAnchorElement | null) => void;
}) {
  const card = useCard(line.id);
  const why = useCardWhy(line.id);
  const runs = useCardRuns(line.id);
  return (
    <p className="flex flex-wrap items-baseline gap-x-2 px-3 py-2 text-sm">
      <Link
        ref={(node) => takeFocus(line.id, node)}
        to={`/board?card=${line.id}`}
        className="font-medium underline"
        style={{ color: 'var(--wz-accent)', overflowWrap: 'anywhere' }}
      >
        {`${t('home.num', { id: line.id })} ${line.title}`}
      </Link>
      <span
        style={{ color: line.refused ? 'var(--wz-danger)' : 'var(--wz-text)', overflowWrap: 'anywhere' }}
      >
        {stateText(line, card.data, why.data, runs.data, viewer)}
      </span>
    </p>
  );
}

/** The live region is always there, empty until something is said in it. */
export function Validated({
  list,
  viewer,
  takeFocus,
}: {
  list: Validation[];
  viewer: Actor;
  takeFocus: (id: number, node: HTMLAnchorElement | null) => void;
}) {
  return (
    <div
      role="status"
      data-validated
      className={list.length > 0 ? 'flex flex-col' : 'contents'}
      style={
        list.length > 0
          ? {
              backgroundColor: 'var(--wz-surface)',
              border: '1px solid var(--wz-border-strong)',
              borderRadius: 'var(--wz-radius-lg)',
            }
          : undefined
      }
    >
      {list.map((line) => (
        <Line key={line.id} line={line} viewer={viewer} takeFocus={takeFocus} />
      ))}
    </div>
  );
}
