import type { BoardEvent } from '../../api/types';
import { t } from '../../i18n';

/**
 * The kinds the page words, each with the fields of its data its sentence names. A kind not here is shown by
 * its name and its data's keys (`eventText`): a kind added later is never hidden (plan §8.6).
 * `keys` is a pseudo field: the names of the data's fields, for the kinds whose data is `{<field>: {from, to}}`.
 */
export const KNOWN_KINDS: Readonly<Record<string, readonly string[]>> = {
  'server.started': ['version', 'schema'],
  'server.recovered': ['runs'],
  'skills.synced': ['written', 'replaced', 'kept'],
  'project.created': ['slug', 'name'],
  'project.updated': ['keys'],
  'project.archived': ['slug'],
  'project.unarchived': ['slug'],
  'project.linked': ['slug', 'to'],
  'project.unlinked': ['slug', 'to'],
  'project.spec_revised': ['slug', 'version'],
  'project.repo_added': ['slug', 'name'],
  'project.repo_updated': ['slug', 'name'],
  'project.repo_removed': ['slug', 'name'],
  'role.saved': ['name'],
  'setting.changed': ['key', 'to'],
  'card.created': ['title'],
  'card.updated': ['keys'],
  'card.moved': ['from', 'to'],
  'card.validated': ['sha'],
  'card.reopened': ['to'],
  'card.reviewed': ['verdict'],
  'card.returned': ['cause'],
  'card.frozen': ['reason'],
  'card.unfrozen': ['how'],
  'card.relaunched': [],
  'card.merged': ['sha'],
  'card.worktree_kept': [],
  'card.cleanup_failed': [],
  'card.pull_request_opened': ['url'],
  'card.pull_request_closed': ['url'],
  'card.archived': [],
  'card.commented': [],
  'proposal.accepted': [],
  'proposal.dismissed': [],
  'request.asked': ['kind'],
  'request.answered': [],
  'request.withdrawn': [],
  'request.applied': [],
  'run.started': ['kind', 'role', 'harness'],
  'run.session': [],
  'run.unsandboxed': ['role'],
  'run.message': ['delivery'],
  'run.nudged': [],
  'run.ended': ['kind', 'outcome', 'cause'],
  'harness.resumed': ['harness'],
  'harness.quota': ['harness', 'name'],
  'deliverable.delivered': ['file'],
  'lead.session': ['harness'],
  'mention.read': ['count'],
  'note.added': [],
  'note.promoted': ['card'],
  'note.discarded': [],
};

/** The families the page knows, in the order the select lists them. */
export const KNOWN_FAMILIES: readonly string[] = [
  ...new Set(Object.keys(KNOWN_KINDS).map((kind) => `${kind.split('.')[0]}.`)),
];

const MAX_VALUE = 60;

const VERDICT_KEYS: Readonly<Record<string, string>> = {
  approve: 'card.review.approved',
  changes: 'card.review.changes_requested',
};

function word(value: unknown): string {
  if (value === null || value === undefined) return t('settings.format.none');
  // A list reads as its count (`server.recovered` runs, `skills.synced` files): never raw JSON in a sentence.
  if (Array.isArray(value)) return String(value.length);
  const text = typeof value === 'string' ? value : JSON.stringify(value);
  return text.length > MAX_VALUE ? `${text.slice(0, MAX_VALUE)}…` : text;
}

function countOf(value: unknown): number {
  if (Array.isArray(value)) return value.length;
  if (typeof value === 'number' && Number.isFinite(value)) return value;
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : 0;
}

/** Looks up `prefix.<value>` in the catalogue; returns the raw value when unknown. */
function label(prefix: string, value: unknown): string {
  if (typeof value !== 'string' || value === '') return word(value);
  const key = `${prefix}.${value}`;
  const found = t(key);
  return found === key ? word(value) : found;
}

function verdictLabel(value: unknown): string {
  if (typeof value !== 'string' || value === '') return word(value);
  const key = Object.hasOwn(VERDICT_KEYS, value) ? VERDICT_KEYS[value] : undefined;
  return key ? t(key) : word(value);
}

function requestKindLabel(value: unknown): string {
  if (typeof value !== 'string' || value === '') return word(value);
  const key = `request.kind.${value}`;
  const found = t(key);
  return found === key ? word(value) : found.toLowerCase();
}

function fieldLabels(prefix: string, data: Record<string, unknown>): string {
  const keys = Object.keys(data);
  if (keys.length === 0) return t('settings.format.none');
  return keys.map((k) => label(prefix, k)).join(', ');
}

function settingValueLabel(value: unknown): string {
  if (typeof value !== 'string' || value === '') return word(value);
  const key = `insights.settingValue.${value}`;
  const found = t(key);
  return found === key ? word(value) : found;
}

function recoveredText(runs: unknown): string {
  if (runs === null || runs === undefined) {
    return t('insights.event.server.recovered.many', { runs: t('settings.format.none') });
  }
  const n = countOf(runs);
  const key =
    n === 0
      ? 'insights.event.server.recovered.zero'
      : n === 1
        ? 'insights.event.server.recovered.one'
        : 'insights.event.server.recovered.many';
  return t(key, { runs: n });
}

function skillsCount(value: unknown, kind: 'written' | 'replaced' | 'kept'): string {
  const n = countOf(value);
  const wordKey = n <= 1 ? `insights.skills.${kind}.one` : `insights.skills.${kind}.many`;
  return `${n} ${t(wordKey)}`;
}

/** The family of a kind, written with its dot (`run.`). */
export function familyOf(kind: string): string {
  const dot = kind.indexOf('.');
  return dot < 0 ? kind : kind.slice(0, dot + 1);
}

/** One event as a sentence; a kind the page does not know is its name and the keys of its data. */
export function eventText(event: BoardEvent): string {
  const data = (event.data ?? {}) as Record<string, unknown>;
  const fields = Object.hasOwn(KNOWN_KINDS, event.kind) ? KNOWN_KINDS[event.kind] : undefined;
  if (!fields) {
    const keys = Object.keys(data);
    return keys.length > 0 ? `${event.kind} (${keys.join(', ')})` : event.kind;
  }
  if (event.kind === 'run.started' && data.kind === 'merge') {
    return t('insights.event.run.started.merge');
  }
  if (event.kind === 'server.recovered') {
    return recoveredText(data.runs);
  }
  if (event.kind === 'skills.synced') {
    return t('insights.event.skills.synced', {
      written: skillsCount(data.written, 'written'),
      replaced: skillsCount(data.replaced, 'replaced'),
      kept: skillsCount(data.kept, 'kept'),
    });
  }
  const vars: Record<string, string> = {};
  for (const field of fields) {
    if (field === 'keys') {
      const prefix = event.kind === 'project.updated' ? 'insights.projectField' : 'insights.cardField';
      vars.keys = fieldLabels(prefix, data);
    } else if (field === 'sha' && typeof data[field] === 'string') {
      vars[field] = data[field].slice(0, 7);
    } else if (field === 'url' && typeof data[field] === 'string') {
      // An address is shown whole: cut short, it loses the number of the pull request.
      vars[field] = data[field];
    } else if ((event.kind === 'card.moved' || event.kind === 'card.reopened') && (field === 'from' || field === 'to')) {
      vars[field] = label('status', data[field]);
    } else if (event.kind === 'card.reviewed' && field === 'verdict') {
      vars.verdict = verdictLabel(data.verdict);
    } else if ((event.kind === 'card.returned' || event.kind === 'run.ended') && field === 'cause') {
      vars.cause = label('cause', data.cause);
    } else if (event.kind === 'card.unfrozen' && field === 'how') {
      vars.how = label('insights.unfrozen', data.how);
    } else if (event.kind === 'request.asked' && field === 'kind') {
      vars.kind = requestKindLabel(data.kind);
    } else if ((event.kind === 'run.started' || event.kind === 'run.ended') && field === 'kind') {
      vars.kind = label('run.kind', data.kind);
    } else if (event.kind === 'run.ended' && field === 'outcome') {
      vars.outcome = label('insights.outcome', data.outcome);
    } else if (event.kind === 'run.message' && field === 'delivery') {
      vars.delivery = label('insights.delivery', data.delivery);
    } else if (event.kind === 'setting.changed' && field === 'key') {
      vars.key = label('insights.setting', data.key);
    } else if (event.kind === 'setting.changed' && field === 'to') {
      vars.to = settingValueLabel(data.to);
    } else {
      vars[field] = word(data[field]);
    }
  }
  return t(`insights.event.${event.kind}`, vars);
}
