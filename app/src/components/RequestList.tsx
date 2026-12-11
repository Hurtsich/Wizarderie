import { useState, type FormEvent } from 'react';
import type { Actor, AnswerRequestBody, Request } from '../api/types';
import { actorName, t } from '../i18n';
import { formatShortTime } from './CardTile';

interface RequestListProps {
  requests: Request[];
  actor: Actor;
  onAnswer: (requestId: number, body: AnswerRequestBody) => Promise<void>;
  onWithdraw: (requestId: number) => Promise<void>;
}

export function RequestList({ requests, actor, onAnswer, onWithdraw }: RequestListProps) {
  const [selectedOptions, setSelectedOptions] = useState<Record<number, number[]>>({});
  const [answerText, setAnswerText] = useState<Record<number, string>>({});

  if (requests.length === 0) {
    return (
      <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
        {t('request.none')}
      </p>
    );
  }

  const toggleOption = (requestId: number, index: number, single: boolean) => {
    setSelectedOptions((prev) => {
      const current = prev[requestId] ?? [];
      if (single) {
        return { ...prev, [requestId]: [index] };
      }
      const exists = current.includes(index);
      return {
        ...prev,
        [requestId]: exists ? current.filter((i) => i !== index) : [...current, index],
      };
    });
  };

  const submitAnswer = async (e: FormEvent, req: Request) => {
    e.preventDefault();
    const options = selectedOptions[req.id] ?? [];
    const text = (answerText[req.id] ?? '').trim();
    await onAnswer(req.id, {
      options,
      text: text || undefined,
    });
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
                {t('request.askedBy', {
                  who: actorName(req.asked_by),
                  time: formatShortTime(req.asked_at),
                })}
              </span>
            </div>

            <p
              className="whitespace-pre-wrap text-sm"
              style={{ color: 'var(--wz-text)', overflowWrap: 'anywhere' }}
            >
              {req.text}
            </p>

            {canAnswer ? (
              <form onSubmit={(e) => void submitAnswer(e, req)} className="flex flex-col gap-2">
                {req.options.length > 0 ? (
                  <div className="flex flex-col gap-1">
                    {req.options.map((label, idx) => {
                      const checked = (selectedOptions[req.id] ?? []).includes(idx);
                      return (
                        <label key={idx} className="flex cursor-pointer items-start gap-2">
                          <input
                            type={req.kind === 'decision' ? 'radio' : 'checkbox'}
                            name={`req-${req.id}`}
                            checked={checked}
                            className="mt-1 shrink-0"
                            onChange={() =>
                              toggleOption(req.id, idx, req.kind === 'decision')
                            }
                          />
                          <span
                            className="min-w-0 flex-1"
                            style={{ color: 'var(--wz-text)', overflowWrap: 'anywhere' }}
                          >
                            {label}
                          </span>
                        </label>
                      );
                    })}
                  </div>
                ) : null}

                <div className="flex gap-1.5">
                  <input
                    type="text"
                    value={answerText[req.id] ?? ''}
                    onChange={(e) =>
                      setAnswerText((prev) => ({ ...prev, [req.id]: e.target.value }))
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
                    className="cursor-pointer px-2.5 py-1 font-medium"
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
            ) : req.options.length > 0 ? (
              <ul className="list-disc pl-5" style={{ color: 'var(--wz-text-muted)' }}>
                {req.options.map((label, idx) => {
                  const chosen = req.answer?.options.includes(idx);
                  return (
                    <li
                      key={idx}
                      style={{
                        color: chosen ? 'var(--wz-success)' : 'var(--wz-text-muted)',
                        fontWeight: chosen ? 600 : 400,
                        overflowWrap: 'anywhere',
                      }}
                    >
                      {label}
                    </li>
                  );
                })}
              </ul>
            ) : null}

            {req.answered_at != null ? (
              <div className="flex flex-col gap-0.5" style={{ color: 'var(--wz-success)' }}>
                <span>
                  {t('request.answeredBy', {
                    who: actorName(req.answered_by ?? ''),
                    time: formatShortTime(req.answered_at),
                  })}
                </span>
                {req.answer?.text ? (
                  <span style={{ color: 'var(--wz-text)', overflowWrap: 'anywhere' }}>
                    {req.answer.text}
                  </span>
                ) : null}
              </div>
            ) : null}

            {req.withdrawn_at != null ? (
              <span style={{ color: 'var(--wz-text-muted)' }}>
                {t('request.withdrawn', { time: formatShortTime(req.withdrawn_at) })}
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
