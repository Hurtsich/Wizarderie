import { useState } from 'react';
import { Link } from 'react-router';
import { useMarkApplied } from '../../api/hooks';
import type { Actor, AnswerLine } from '../../api/types';
import { byActor, t } from '../../i18n';

function Answer({ req, actor }: { req: AnswerLine; actor: Actor }) {
  const apply = useMarkApplied();
  const [note, setNote] = useState('');
  const applied = req.applied_at != null;
  return (
    <li className="flex flex-col gap-1 px-3 py-2 text-sm" data-answer-id={req.id}>
      <Link
        to={`/requests/${req.id}`}
        className="hover:underline"
        style={{ color: 'var(--wz-text)' }}
      >
        {req.text}
      </Link>
      {applied ? (
        <span className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('home.answers.appliedBy', {
            by: byActor(req.applied_by ?? '', actor),
          })}
          {req.applied_note ? `${t('home.dash')}${req.applied_note}` : ''}
        </span>
      ) : req.agent_applies ? (
        // The agent of the card is told the answer and told to say what it did with it: the page
        // offers nothing the agent will do on its own.
        <span className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('home.answers.toApply')}
          {t('home.dash')}
          {t('home.answers.agentApplies')}
        </span>
      ) : (
        <form
          className="flex flex-wrap items-center gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            apply.mutate({
              requestId: req.id,
              body: { note: note.trim() || null },
            });
          }}
        >
          <span className="text-xs font-medium" style={{ color: 'var(--wz-warning)' }}>
            {t('home.answers.toApply')}
          </span>
          <input
            aria-label={t('home.answers.note')}
            placeholder={t('home.answers.note')}
            value={note}
            onChange={(e) => setNote(e.target.value)}
            className="min-w-0 flex-1 px-2 py-1 text-xs"
            style={{
              border: '1px solid var(--wz-border)',
              borderRadius: 'var(--wz-radius)',
              backgroundColor: 'var(--wz-surface)',
              color: 'var(--wz-text)',
            }}
          />
          <button
            type="submit"
            className="px-2 py-1 text-xs font-medium"
            style={{
              backgroundColor: 'var(--wz-accent)',
              color: 'var(--wz-text-inverse)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            {t('home.answers.apply')}
          </button>
        </form>
      )}
    </li>
  );
}

export function Answers({ answers, actor }: { answers: AnswerLine[]; actor: Actor }) {
  return (
    <section
      data-block="answers"
      aria-label={t('home.answers')}
      style={{
        backgroundColor: 'var(--wz-surface)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius-lg)',
      }}
    >
      <h3
        className="px-3 pt-2 text-xs font-semibold uppercase"
        style={{ color: 'var(--wz-text-muted)' }}
      >
        {t('home.answers')}
      </h3>
      {answers.length === 0 ? (
        <p className="px-3 py-2 text-xs" style={{ color: 'var(--wz-text-muted)' }}>
          {t('home.answers.none')}
        </p>
      ) : (
        <ul>
          {answers.map((r) => (
            <Answer key={r.id} req={r} actor={actor} />
          ))}
        </ul>
      )}
    </section>
  );
}
