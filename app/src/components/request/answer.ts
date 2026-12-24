import type { Actor, Field, FieldValue, Request, RequestAnswer } from '../../api/types';
import { dateLocale, t } from '../../i18n';

/** What the user has typed so far: the choice, one value a field, the words of their own. */
export interface Draft {
  choice: string | null;
  values: Record<string, string | boolean>;
  text: string;
}

/** The word for « none of these » (`rules::NONE_OF_THESE`). */
export const NONE_OF_THESE = 'none';

/** The two words a trial and a validation are answered with (`rules::verdicts`). */
const VERDICTS = {
  trial: ['passed', 'failed'],
  validation: ['approved', 'changes'],
} as const;

/** The choices that cannot be sent without words of one's own (§7.4, 2). */
const NEEDS_TEXT = new Set([NONE_OF_THESE, 'failed', 'changes']);

/** A decision of I1 that kept no option takes any choice, null included (§7.4, 1). */
function isFree(request: Request): boolean {
  return request.kind === 'decision' && (request.form.options ?? []).length === 0;
}

/**
 * A decision's options as every place shows them: the recommended one first, the others in the order
 * they were asked in.
 */
export function orderedOptions(request: Request) {
  return [...(request.form.options ?? [])].sort(
    (a, b) => Number(b.recommended ?? false) - Number(a.recommended ?? false),
  );
}

/** What to choose from: a decision's options then `none`, or the two verdicts. The board's own words come from the catalogue. */
export function choices(request: Request): { id: string; label: string }[] {
  if (request.kind === 'decision') {
    return [
      ...orderedOptions(request).map((o) => ({ id: o.id, label: o.label })),
      { id: NONE_OF_THESE, label: t('request.verdict.none') },
    ];
  }
  return VERDICTS[request.kind].map((id) => ({ id, label: t(`request.verdict.${id}`) }));
}

/** The text of a number field holds a finite number. */
function isNumber(text: string): boolean {
  const trimmed = text.trim();
  return trimmed !== '' && Number.isFinite(Number(trimmed));
}

function hasValue(field: Field, draft: Draft): boolean {
  const value = draft.values[field.id];
  if (value === undefined) return false;
  return typeof value === 'boolean' || value.trim() !== '';
}

/**
 * What stops the draft from being sent, as catalogue keys (`request.problem.*`), the way §7.4 would refuse it:
 * the button says it before the server does, and the server stays the judge.
 */
export function problems(request: Request, draft: Draft): string[] {
  const found: string[] = [];
  if (draft.choice === null) {
    if (!isFree(request)) found.push('request.problem.choice');
  } else if (NEEDS_TEXT.has(draft.choice) && draft.text.trim() === '') {
    found.push(
      draft.choice === NONE_OF_THESE ? 'request.problem.noneText' : 'request.problem.verdictText',
    );
  }
  for (const field of request.form.fields ?? []) {
    const value = draft.values[field.id];
    if (field.kind.type === 'number' && typeof value === 'string' && value.trim() !== '' && !isNumber(value)) {
      found.push('request.problem.number');
    } else if (field.required && draft.choice !== NONE_OF_THESE && !hasValue(field, draft)) {
      found.push('request.problem.required');
    }
  }
  return [...new Set(found)];
}

/** The answer a draft makes: a number field's text is a number, and a field left empty has no key. */
export function toAnswer(request: Request, draft: Draft): RequestAnswer {
  const values: Record<string, FieldValue> = {};
  for (const field of request.form.fields ?? []) {
    const value = draft.values[field.id];
    if (value === undefined) continue;
    if (typeof value === 'boolean') {
      values[field.id] = value;
    } else if (value.trim() !== '') {
      values[field.id] = field.kind.type === 'number' ? Number(value.trim()) : value;
    }
  }
  const answer: RequestAnswer = { values };
  if (draft.choice !== null) answer.choice = draft.choice;
  const text = draft.text.trim();
  if (text !== '') answer.text = text;
  return answer;
}

/** Whoever may take a request back: the user, the lead, the run that asked. */
export function mayWithdraw(actor: Actor, request: Request): boolean {
  if (request.answered_at != null || request.withdrawn_at != null) return false;
  if (actor.type === 'human' || actor.type === 'lead') return true;
  return actor.type === 'agent' && request.run_id != null && actor.run === request.run_id;
}

/** The day and the hour, in the page's language (« le 23 déc. 2026 à 21:12 » / « on Dec 23, 2026 at 9:12 PM »). */
export function when(timestampMs: number): string {
  const date = new Date(timestampMs);
  if (Number.isNaN(date.getTime())) return '';
  const locale = dateLocale();
  const day = date.toLocaleDateString(locale, { dateStyle: 'medium' });
  const time = date.toLocaleTimeString(locale, { timeStyle: 'short' });
  return t('request.dateAt', { date: day, time });
}

/** Who answered, as the viewer reads it: only the user answers a request (`rules::check_answer`). */
export function answeredLine(viewer: Actor, time: string, dated = false): string {
  if (dated) {
    return t(viewer.type === 'human' ? 'request.answeredByYouDate' : 'request.answeredByDate', { time });
  }
  return t(viewer.type === 'human' ? 'request.answeredByYou' : 'request.answeredBy', { time });
}

/** The words of a choice already made: an option's label, or the board's word. */
export function choiceLabel(request: Request, id: string): string {
  return choices(request).find((c) => c.id === id)?.label ?? id;
}
