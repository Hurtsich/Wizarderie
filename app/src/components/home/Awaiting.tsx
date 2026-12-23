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

function CardItem({ line, note }: { line: CardLine; note?: string }) {
  return (
    <li>
      <Link to={`/board?card=${line.id}`} className={LINK} style={{ color: 'var(--wz-text)' }}>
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
    </li>
  );
}

/** What waits for the user: the first line, then the blocks as the server gave them. Computes nothing. */
export function Awaiting({ home, actor }: { home: Home; actor: Actor }) {
  const read = useReadMentions();
  const { count } = home;
  // The server sends every list; a missing one is an empty block, never a crash.
  const {
    requests = [],
    validations = [],
    reviews = [],
    gestures = [],
    mentions = [],
  } = home.awaiting ?? {};
  const mine = validations.filter((v) => !v.lead_validates);
  const lead = validations.filter((v) => v.lead_validates);
  const first =
    count === 0
      ? t('home.nothing')
      : count === 1
        ? t('home.waitingOne')
        : t('home.waiting', { count });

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
              <Link to={`/requests/${r.id}`} className={LINK} style={{ color: 'var(--wz-text)' }}>
                {r.text}{' '}
                <span className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                  {`${t('home.dash')}${t('home.requestBy', { card: t('home.card', { id: r.card_id }), who: actorName(r.asked_by) })}`}
                </span>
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
