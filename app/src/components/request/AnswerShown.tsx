import { useState, type FormEvent } from 'react';
import type { Actor, Request } from '../../api/types';
import { byActor, t } from '../../i18n';
import { answeredLine, choiceLabel, when } from './answer';

const muted = { color: 'var(--wz-text-muted)' } as const;
const wrap = { overflowWrap: 'anywhere' } as const;

/** What a value of a field reads as: a tick is yes or no, the rest is itself. */
function shown(value: string | number | boolean): string {
  if (typeof value === 'boolean') return t(value ? 'request.yes' : 'request.no');
  return String(value);
}

interface AnswerShownProps {
  request: Request;
  /** Who is reading the page. */
  actor: Actor;
  /** Says what was done with the answer; given to whoever may (the user, the lead). */
  onApplied?: (note: string) => Promise<void>;
  error?: string | null;
}

/** The answer of a closed request, by the words the form used, and whether it was applied. */
export function AnswerShown({ request, actor, onApplied, error }: AnswerShownProps) {
  const [note, setNote] = useState('');
  const [sending, setSending] = useState(false);
  const answer = request.answer;
  const fields = request.form.fields ?? [];
  const values = Object.entries(answer?.values ?? {});

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!onApplied || sending) return;
    setSending(true);
    try {
      await onApplied(note.trim());
    } catch {
      // The page shows the refusal.
    } finally {
      setSending(false);
    }
  };

  return (
    <section
      data-answer-shown
      className="flex min-w-0 flex-col gap-2 p-3 text-sm"
      style={{
        backgroundColor: 'var(--wz-surface-muted)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius)',
      }}
    >
      <h3 className="font-semibold" style={{ color: 'var(--wz-success)' }}>
        {answeredLine(actor, when(request.answered_at ?? 0), true)}
      </h3>
      {answer?.choice ? (
        <p className="flex flex-wrap gap-x-2" style={wrap}>
          <span style={muted}>{t('request.choiceIs')}</span>
          <strong>{choiceLabel(request, answer.choice)}</strong>
        </p>
      ) : null}
      {values.length > 0 ? (
        <dl className="flex flex-col gap-0.5">
          {values.map(([id, value]) => (
            <div key={id} className="flex flex-wrap gap-x-2" style={wrap}>
              <dt style={muted}>{t('request.fieldIs', { label: fields.find((f) => f.id === id)?.label ?? id })}</dt>
              <dd>{shown(value)}</dd>
            </div>
          ))}
        </dl>
      ) : null}
      {answer?.text ? (
        <p className="whitespace-pre-wrap" style={wrap}>
          {answer.text}
        </p>
      ) : null}

      {request.withdrawn_at == null ? (
        request.applied_at != null ? (
          <p data-applied="true" style={muted}>
            {t(request.applied_note ? 'request.appliedWithNote' : 'request.appliedByDate', {
              by: byActor(request.applied_by ?? '', actor),
              time: when(request.applied_at),
              note: request.applied_note ?? '',
            })}
          </p>
        ) : (
          <>
            <p data-applied="false" style={muted}>
              {t('request.toApply')}
            </p>
            {onApplied ? (
              <form onSubmit={(e) => void submit(e)} className="flex flex-col gap-2">
                <label className="flex min-w-0 flex-col gap-1">
                  <span>{t('request.appliedNote')}</span>
                  <input
                    type="text"
                    value={note}
                    onChange={(e) => setNote(e.target.value)}
                    className="w-full px-2 py-1 text-sm"
                    style={{
                      backgroundColor: 'var(--wz-surface)',
                      color: 'var(--wz-text)',
                      border: '1px solid var(--wz-border-strong)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  />
                </label>
                {error ? (
                  <p role="alert" style={{ color: 'var(--wz-danger)', ...wrap }}>
                    {error}
                  </p>
                ) : null}
                <div>
                  <button
                    type="submit"
                    disabled={sending}
                    className="cursor-pointer px-3 py-1.5 font-medium disabled:opacity-50"
                    style={{
                      backgroundColor: 'var(--wz-accent)',
                      color: 'var(--wz-text-inverse)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  >
                    {t('request.markApplied')}
                  </button>
                </div>
              </form>
            ) : null}
          </>
        )
      ) : null}
    </section>
  );
}
