import { useState, type FormEvent, type ReactNode } from 'react';
import { Link, useInRouterContext } from 'react-router';
import type { Actor, Request, RequestAnswer, RequestKind } from '../api/types';
import { byActor, t } from '../i18n';
import { formatShortTime } from './CardTile';
import { answeredLine, orderedOptions } from './request/answer';

interface RequestListProps {
  requests: Request[];
  actor: Actor;
  onAnswer: (requestId: number, body: RequestAnswer) => Promise<void>;
  onWithdraw: (requestId: number) => Promise<void>;
}

/** The words a trial or a validation is answered with; a decision is answered with its options. */
const VERDICTS: Record<RequestKind, string[]> = {
  decision: [],
  trial: ['passed', 'failed'],
  validation: ['approved', 'changes'],
};

/** A link to a request's page: a route inside the app, a plain address where no router is around. */
function PageLink({ id, children, ...rest }: { id: number; children: ReactNode; className?: string }) {
  const inRouter = useInRouterContext();
  const style = { color: 'var(--wz-accent)' };
  const to = `/requests/${id}`;
  return inRouter ? (
    <Link to={to} style={style} {...rest}>
      {children}
    </Link>
  ) : (
    <a href={to} style={style} {...rest}>
      {children}
    </a>
  );
}

/** What a request offers to choose from: its options' ids and labels, then the board's own word. */
function choicesOf(req: Request): { id: string; label: string; recommended: boolean }[] {
  if (req.kind === 'decision') {
    return [
      ...orderedOptions(req).map((o) => ({
        id: o.id,
        label: o.label,
        recommended: o.recommended ?? false,
      })),
      { id: 'none', label: t('request.verdict.none'), recommended: false },
    ];
  }
  return VERDICTS[req.kind].map((id) => ({
    id,
    label: t(`request.verdict.${id}`),
    recommended: false,
  }));
}

export function RequestList({ requests, actor, onAnswer, onWithdraw }: RequestListProps) {
  const [chosen, setChosen] = useState<Record<number, string>>({});
  const [answerText, setAnswerText] = useState<Record<number, string>>({});

  if (requests.length === 0) {
    return (
      <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
        {t('request.none')}
      </p>
    );
  }

  const submitAnswer = async (e: FormEvent, req: Request) => {
    e.preventDefault();
    const choice = chosen[req.id];
    if (!choice) return;
    const text = (answerText[req.id] ?? '').trim();
    await onAnswer(req.id, { choice, text: text || undefined });
    setAnswerText((prev) => ({ ...prev, [req.id]: '' }));
  };

  return (
    <ul className="flex flex-col gap-2">
      {requests.map((req) => {
        const isOpen = req.answered_at == null && req.withdrawn_at == null;
        const canAnswer = isOpen && actor.type === 'human';
        const canWithdraw =
          isOpen &&
          (actor.type === 'human' ||
            actor.type === 'lead' ||
            (actor.type === 'agent' && req.run_id != null && actor.run === req.run_id));

        return (
          <li
            key={req.id}
            data-request-id={req.id}
            className="flex flex-col gap-2 p-2.5 text-xs"
            style={{
              backgroundColor: 'var(--wz-surface-muted)',
              border: '1px solid var(--wz-border)',
              borderRadius: 'var(--wz-radius)',
            }}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <span
                  className="px-1.5 py-0.5 font-medium"
                  style={{
                    backgroundColor: 'var(--wz-accent-soft)',
                    color: 'var(--wz-accent)',
                    borderRadius: 'var(--wz-radius-sm)',
                  }}
                >
                  {t(`request.kind.${req.kind}`)}
                </span>
                <span className="font-mono" style={{ color: 'var(--wz-text-muted)' }}>
                  {t('card.idPrefix', { id: req.id })}
                </span>
              </div>
              <span style={{ color: 'var(--wz-text-muted)' }}>
                {t(req.asked_by === 'user' && actor.type === 'human' ? 'request.askedByYou' : 'request.askedBy', {
                  by: byActor(req.asked_by, actor),
                  time: formatShortTime(req.asked_at),
                })}
              </span>
            </div>

            <p
              className="whitespace-pre-wrap text-sm"
              style={{ color: 'var(--wz-text)', overflowWrap: 'anywhere' }}
            >
              <PageLink id={req.id} className="underline">
                {req.text}
              </PageLink>
            </p>

            {req.form.context ? (
              <p
                className="whitespace-pre-wrap"
                style={{
                  color: 'var(--wz-text-muted)',
                  overflowWrap: 'anywhere',
                }}
              >
                {req.form.context}
              </p>
            ) : null}

            {canAnswer && (req.form.fields ?? []).length > 0 ? (
              <PageLink id={req.id} className="underline">
                {t('request.openPage')}
              </PageLink>
            ) : canAnswer ? (
              <form onSubmit={(e) => void submitAnswer(e, req)} className="flex flex-col gap-2">
                <div className="flex flex-col gap-1">
                  {choicesOf(req).map((choice) => (
                    <label key={choice.id} className="flex cursor-pointer items-start gap-2">
                      <input
                        type="radio"
                        name={`req-${req.id}`}
                        value={choice.id}
                        checked={chosen[req.id] === choice.id}
                        className="mt-1 shrink-0"
                        onChange={() =>
                          setChosen((prev) => ({
                            ...prev,
                            [req.id]: choice.id,
                          }))
                        }
                      />
                      <span
                        className="min-w-0 flex-1"
                        style={{
                          color: 'var(--wz-text)',
                          overflowWrap: 'anywhere',
                        }}
                      >
                        {choice.recommended
                          ? t('request.recommendedOption', { label: choice.label })
                          : choice.label}
                      </span>
                    </label>
                  ))}
                </div>

                <div className="flex gap-1.5">
                  <input
                    type="text"
                    value={answerText[req.id] ?? ''}
                    onChange={(e) =>
                      setAnswerText((prev) => ({
                        ...prev,
                        [req.id]: e.target.value,
                      }))
                    }
                    placeholder={t('request.answerPlaceholder')}
                    className="min-w-0 flex-1 px-2 py-1 text-xs"
                    style={{
                      backgroundColor: 'var(--wz-surface)',
                      color: 'var(--wz-text)',
                      border: '1px solid var(--wz-border)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  />
                  <button
                    type="submit"
                    disabled={!chosen[req.id]}
                    className="cursor-pointer px-2.5 py-1 font-medium disabled:cursor-not-allowed disabled:opacity-50"
                    style={{
                      backgroundColor: 'var(--wz-accent)',
                      color: 'var(--wz-text-inverse)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  >
                    {t('request.answer')}
                  </button>
                </div>
              </form>
            ) : (req.form.options ?? []).length > 0 ? (
              <ul className="list-disc pl-5" style={{ color: 'var(--wz-text-muted)' }}>
                {orderedOptions(req).map((option) => {
                  const picked = req.answer?.choice === option.id;
                  return (
                    <li
                      key={option.id}
                      style={{
                        color: picked ? 'var(--wz-success)' : 'var(--wz-text-muted)',
                        fontWeight: picked ? 600 : 400,
                        overflowWrap: 'anywhere',
                      }}
                    >
                      {option.label}
                    </li>
                  );
                })}
              </ul>
            ) : null}

            {req.answered_at != null ? (
              <div className="flex flex-col gap-0.5" style={{ color: 'var(--wz-success)' }}>
                <span>
                  {answeredLine(actor, formatShortTime(req.answered_at))}
                </span>
                {req.answer?.choice && (req.form.options ?? []).length === 0 ? (
                  <span
                    style={{
                      color: 'var(--wz-text)',
                      overflowWrap: 'anywhere',
                    }}
                  >
                    {t(`request.verdict.${req.answer.choice}`)}
                  </span>
                ) : null}
                {req.answer?.text ? (
                  <span
                    style={{
                      color: 'var(--wz-text)',
                      overflowWrap: 'anywhere',
                    }}
                  >
                    {req.answer.text}
                  </span>
                ) : null}
              </div>
            ) : null}

            {req.answered_at != null && req.withdrawn_at == null ? (
              <span style={{ color: 'var(--wz-text-muted)' }}>
                {req.applied_at != null
                  ? t('request.appliedBy', {
                      by: byActor(req.applied_by ?? '', actor),
                      time: formatShortTime(req.applied_at),
                    })
                  : t('request.toApply')}
              </span>
            ) : null}

            {req.withdrawn_at != null ? (
              <span style={{ color: 'var(--wz-text-muted)' }}>
                {t('request.withdrawn', {
                  time: formatShortTime(req.withdrawn_at),
                })}
              </span>
            ) : null}

            {canWithdraw ? (
              <div className="flex justify-end">
                <button
                  type="button"
                  onClick={() => void onWithdraw(req.id)}
                  className="cursor-pointer underline"
                  style={{ color: 'var(--wz-text-muted)' }}
                >
                  {t('request.withdraw')}
                </button>
              </div>
            ) : null}
          </li>
        );
      })}
    </ul>
  );
}
