import { Link } from 'react-router';
import { useReadMentions } from '../../api/hooks';
import type { Actor, Home } from '../../api/types';

type CardLine = Home['awaiting']['gestures'][number];
import { actorName, byActor, t } from '../../i18n';

// What waits for the user is the page's strongest element: larger words, a strong frame, a lifted shadow the other
// blocks of the page do not have.
const LINK = 'block px-3 py-2 text-base hover:underline';

function Block({ id, title, children }: { id: string; title: string; children: React.ReactNode }) {
  return (
    <section
      data-block={id}
      aria-label={title}
      className="flex flex-col"
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border-strong)',
        borderRadius: 'var(--wz-radius-lg)',
        boxShadow: 'var(--wz-shadow-md)',
      }}
    >
      <h3
        className="px-3 pt-2.5 text-xs font-semibold uppercase"
        style={{ color: 'var(--wz-text)' }}
      >
        {title}
      </h3>
      <ul className="flex flex-col">{children}</ul>
    </section>
  );
}

function CardItem({
  line,
  note,
  onValidate,
}: {
  line: CardLine;
  note?: string;
  onValidate?: () => void;
}) {
  return (
    <li className="flex flex-wrap items-center gap-2 px-3 py-2">
      <Link
        to={`/board?card=${line.id}`}
        className="min-w-0 flex-1 px-3 py-2 text-base hover:underline"
        style={{ color: 'var(--wz-text)' }}
      >
        <span className="font-mono text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('home.num', { id: line.id })}
        </span>{' '}
        {line.title}
        {note ? (
          <span className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
            {`${t('home.dash')}${note}`}
          </span>
        ) : null}
      </Link>
      {onValidate ? (
        <button
          type="button"
          data-validate-card={line.id}
          onClick={() => onValidate()}
          className="shrink-0 cursor-pointer px-3 py-1.5 text-xs font-semibold"
          style={{
            backgroundColor: 'var(--wz-success)',
            color: 'var(--wz-text-inverse)',
            borderRadius: 'var(--wz-radius)',
          }}
        >
          {t('panel.validate')}
        </button>
      ) : null}
    </li>
  );
}

/** What waits for the user: the first line, then the blocks as the server gave them. Computes nothing. */
export function Awaiting({
  home,
  actor,
  onValidate,
}: {
  home: Home;
  actor: Actor;
  onValidate?: (cardId: number, title: string) => void;
}) {
  const read = useReadMentions();
  const { count, lead_present: leadPresent } = home;
  // The server sends every list; a missing one is an empty block, never a crash.
  const {
    requests = [],
    validations = [],
    reviews = [],
    gestures = [],
    stopped = [],
    mentions = [],
  } = home.awaiting ?? {};
  // Without a lead session, nobody will validate the cards the lead may: they are the user's,
  // as today the others are. With one, the lead keeps its own cards, as today.
  const mine = leadPresent
    ? validations.filter((v) => !v.lead_validates)
    : validations;
  const lead = leadPresent ? validations.filter((v) => v.lead_validates) : [];
  const first =
    count === 0
      ? t('home.nothing')
      : count === 1
        ? t('home.waitingOne')
        : t('home.waiting', { count });
  // The validation of a line is offered where the page can carry it, to the one who may: the
  // user for every card of the merged block, the lead for the cards the rule says it may.
  const validateOf = (line: CardLine, leadValidates: boolean) => {
    const may = actor.type === 'human' || (actor.type === 'lead' && leadValidates);
    return onValidate && !leadPresent && may ? () => onValidate(line.id, line.title) : undefined;
  };

  return (
    <div className="flex flex-col gap-3">
      <p
        data-home-count={count}
        className="text-xl font-semibold"
        style={{ color: 'var(--wz-text)' }}
      >
        {first}
      </p>
      {requests.length > 0 ? (
        <Block id="requests" title={t('home.block.requests')}>
          {requests.map((r) => (
            <li key={r.id}>
              <Link
                to={`/requests/${r.id}`}
                className="group flex flex-wrap items-center gap-2 px-3 py-2 text-base"
                style={{ color: 'var(--wz-text)' }}
              >
                <span className="min-w-0 flex-1 basis-56 px-3 py-2 group-hover:underline">
                  {r.text}{' '}
                  <span className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                    {`${t('home.dash')}${t('home.requestBy', { card: t('home.card', { id: r.card_id }), who: actorName(r.asked_by) })}`}
                  </span>
                </span>
                {/* The whole line opens the request: this says so, to the one who can answer it. */}
                {actor.type === 'human' ? (
                  <span
                    data-answer-action
                    className="ml-auto shrink-0 px-3 py-1.5 text-xs font-semibold"
                    style={{
                      backgroundColor: 'var(--wz-accent)',
                      color: 'var(--wz-text-inverse)',
                      borderRadius: 'var(--wz-radius)',
                    }}
                  >
                    {t('home.answerAction')}
                  </span>
                ) : null}
              </Link>
            </li>
          ))}
        </Block>
      ) : null}
      {mine.length > 0 ? (
        <Block id="validations" title={t('home.block.validations')}>
          {mine.map((v) => (
            <CardItem
              key={v.card.id}
              line={v.card}
              note={t('home.approvedBy', { by: byActor(v.approved_by, actor) })}
              onValidate={validateOf(v.card, v.lead_validates)}
            />
          ))}
        </Block>
      ) : null}
      {reviews.length > 0 ? (
        <Block id="reviews" title={t('home.block.reviews')}>
          {reviews.map((c) => (
            <CardItem key={c.id} line={c} />
          ))}
        </Block>
      ) : null}
      {gestures.length > 0 ? (
        <Block id="gestures" title={t('home.block.gestures')}>
          {gestures.map((c) => (
            <CardItem
              key={c.id}
              line={c}
              note={c.gesture_for != null ? t('home.gestureFor', { id: c.gesture_for }) : undefined}
            />
          ))}
        </Block>
      ) : null}
      {stopped.length > 0 ? (
        <Block id="stopped" title={t('home.block.stopped')}>
          {stopped.map((c) => (
            <CardItem key={c.id} line={c} note={t('card.stopped')} />
          ))}
        </Block>
      ) : null}
      {mentions.length > 0 ? (
        <Block id="mentions" title={t('home.block.mentions')}>
          {mentions.map((m) => (
            <li key={m.id}>
              <Link
                to={`/board?card=${m.card_id}`}
                className={LINK}
                style={{ color: 'var(--wz-text)' }}
                onClick={() => read.mutate({ card: m.card_id })}
              >
                <span className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                  {t('home.mentionBy', {
                    author: actorName(m.author),
                    id: m.card_id,
                  })}
                </span>{' '}
                {m.excerpt}
              </Link>
            </li>
          ))}
        </Block>
      ) : null}
      {lead.length > 0 ? (
        <div data-block="lead-validates">
          <Block id="lead" title={t('home.block.lead')}>
            {lead.map((v) => (
              <CardItem key={v.card.id} line={v.card} />
            ))}
          </Block>
        </div>
      ) : null}
    </div>
  );
}
