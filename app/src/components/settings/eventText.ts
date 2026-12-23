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

function word(value: unknown): string {
  if (value === null || value === undefined) return t('settings.format.none');
  // A list reads as its count (`server.recovered` runs, `skills.synced` files): never raw JSON in a sentence.
  if (Array.isArray(value)) return String(value.length);
  const text = typeof value === 'string' ? value : JSON.stringify(value);
  return text.length > MAX_VALUE ? `${text.slice(0, MAX_VALUE)}…` : text;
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
  const vars: Record<string, string> = {};
  for (const field of fields) {
    if (field === 'keys') vars.keys = Object.keys(data).join(', ') || t('settings.format.none');
    else if ((field === 'sha') && typeof data[field] === 'string') vars[field] = data[field].slice(0, 7);
    // An address is shown whole: cut short, it loses the number of the pull request.
    else if (field === 'url' && typeof data[field] === 'string') vars[field] = data[field];
    else vars[field] = word(data[field]);
  }
  return t(`insights.event.${event.kind}`, vars);
}
