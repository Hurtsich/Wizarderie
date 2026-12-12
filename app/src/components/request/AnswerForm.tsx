import { useId, useState, type CSSProperties, type FormEvent } from 'react';
import type { Field, Request, RequestAnswer } from '../../api/types';
import { t } from '../../i18n';
import { choices, problems, toAnswer, type Draft } from './answer';

const muted = { color: 'var(--wz-text-muted)' } as const;
const control: CSSProperties = {
  backgroundColor: 'var(--wz-surface)',
  color: 'var(--wz-text)',
  border: '1px solid var(--wz-border-strong)',
  borderRadius: 'var(--wz-radius-sm)',
  maxWidth: '100%',
};

interface AnswerFormProps {
  request: Request;
  /** Sends the answer; a refusal is thrown and shown under the form, the draft is kept. */
  onSend: (answer: RequestAnswer) => Promise<void>;
  /** The server's refusal, in the page's language. */
  error?: string | null;
}

function FieldControl({
  field,
  value,
  onChange,
}: {
  field: Field;
  value: string | boolean | undefined;
  onChange: (value: string | boolean) => void;
}) {
  const id = useId();
  const text = typeof value === 'string' ? value : '';
  const label = (
    <>
      {field.label}
      {field.required ? <span className="ml-1" style={muted}>{t('request.required')}</span> : null}
    </>
  );
  const kind = field.kind;
  if (kind.type === 'check') {
    return (
      <label className="flex items-start gap-2 text-sm" data-field-id={field.id}>
        <input
          type="checkbox"
          checked={value === true}
          className="mt-1 shrink-0"
          onChange={(e) => onChange(e.target.checked)}
        />
        <span className="min-w-0" style={{ overflowWrap: 'anywhere' }}>
          {label}
        </span>
      </label>
    );
  }
  let input;
  switch (kind.type) {
    case 'long':
      input = (
        <textarea
          id={id}
          rows={4}
          value={text}
          className="w-full px-2 py-1 text-sm"
          style={control}
          onChange={(e) => onChange(e.target.value)}
        />
      );
      break;
    case 'number':
      input = (
        <span className="flex items-center gap-2">
          <input
            id={id}
            type="text"
            inputMode="decimal"
            value={text}
            className="min-w-0 flex-1 px-2 py-1 text-sm"
            style={control}
            onChange={(e) => onChange(e.target.value)}
          />
          {kind.unit ? <span style={muted}>{kind.unit}</span> : null}
        </span>
      );
      break;
    case 'choice':
      input = (
        <select
          id={id}
          value={text}
          className="w-full px-2 py-1 text-sm"
          style={control}
          onChange={(e) => onChange(e.target.value)}
        >
          <option value="" />
          {kind.options.map((option) => (
            <option key={option} value={option}>
              {option}
            </option>
          ))}
        </select>
      );
      break;
    default:
      input = (
        <input
          id={id}
          type="text"
          value={text}
          className="w-full px-2 py-1 text-sm"
          style={control}
          onChange={(e) => onChange(e.target.value)}
        />
      );
  }
  return (
    <div className="flex min-w-0 flex-col gap-1 text-sm" data-field-id={field.id}>
      <label htmlFor={id} style={{ overflowWrap: 'anywhere' }}>
        {label}
      </label>
      {input}
    </div>
  );
}

/** The form of an open request: the choice, the fields, the words, one button that says what is missing. */
export function AnswerForm({ request, onSend, error }: AnswerFormProps) {
  const [draft, setDraft] = useState<Draft>({ choice: null, values: {}, text: '' });
  const [sending, setSending] = useState(false);
  const group = useId();
  const missing = problems(request, draft);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (missing.length > 0 || sending) return;
    setSending(true);
    try {
      await onSend(toAnswer(request, draft));
    } catch {
      // The page shows the refusal under the form; the draft stays.
    } finally {
      setSending(false);
    }
  };

  return (
    <form
      data-answer-form
      onSubmit={(e) => void submit(e)}
      className="flex min-w-0 flex-col gap-3 p-3"
      style={{
        backgroundColor: 'var(--wz-surface-muted)',
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius)',
      }}
    >
      <h3 className="text-sm font-semibold">{t('request.yourAnswer')}</h3>

      <fieldset className="flex min-w-0 flex-col gap-1 text-sm">
        <legend className="mb-1 text-xs font-semibold uppercase" style={muted}>
          {t('request.yourChoice')}
        </legend>
        {choices(request).map((choice) => (
          <label key={choice.id} className="flex cursor-pointer items-start gap-2">
            <input
              type="radio"
              name={group}
              value={choice.id}
              checked={draft.choice === choice.id}
              className="mt-1 shrink-0"
              onChange={() => setDraft((d) => ({ ...d, choice: choice.id }))}
            />
            <span className="min-w-0" style={{ overflowWrap: 'anywhere' }}>
              {choice.label}
            </span>
          </label>
        ))}
      </fieldset>

      {(request.form.fields ?? []).map((field) => (
        <FieldControl
          key={field.id}
          field={field}
          value={draft.values[field.id]}
          onChange={(value) => setDraft((d) => ({ ...d, values: { ...d.values, [field.id]: value } }))}
        />
      ))}

      <label className="flex min-w-0 flex-col gap-1 text-sm">
        <span>{t('request.yourWords')}</span>
        <textarea
          rows={3}
          value={draft.text}
          placeholder={t('request.answerPlaceholder')}
          className="w-full px-2 py-1 text-sm"
          style={control}
          onChange={(e) => setDraft((d) => ({ ...d, text: e.target.value }))}
        />
      </label>

      {missing.length > 0 ? (
        <ul data-problems className="list-disc pl-5 text-xs" style={{ color: 'var(--wz-danger)' }}>
          {missing.map((key) => (
            <li key={key}>{t(key)}</li>
          ))}
        </ul>
      ) : null}

      {error ? (
        <p role="alert" data-answer-error className="text-sm" style={{ color: 'var(--wz-danger)', overflowWrap: 'anywhere' }}>
          {error}
        </p>
      ) : null}

      <div>
        <button
          type="submit"
          disabled={missing.length > 0 || sending}
          className="cursor-pointer px-3 py-1.5 text-sm font-medium disabled:cursor-not-allowed disabled:opacity-50"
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
  );
}
