import type { Actor, PullRequestReason, Why } from '../api/types';
import { actorName, byActor, dateLocale, t } from '../i18n';
import { harnessText } from './harnessText';

type Vars = Record<string, string | number>;

function pullRequestReasonText(
  reason: PullRequestReason | null | undefined,
  detail: string | null | undefined,
): string | null {
  if (reason) {
    switch (reason.code) {
      case 'conflict':
      case 'no_merge_run':
        return t(`why.pr.${reason.code}`);
      case 'forge_unreachable':
      case 'forge_unavailable':
      case 'main_cannot_follow':
      case 'other':
        return t(`why.pr.${reason.code}`, { detail: flat(reason.detail) });
      case 'main_dirty':
        return t('why.pr.main_dirty', { files: reason.files.join(', ') });
      case 'main_moved':
        return t('why.pr.main_moved', { remote: reason.remote });
      case 'commit_missing':
        return t('why.pr.commit_missing', { base: reason.base });
      default:
        // Unknown code from a newer engine: fall back to the server's detail string.
        break;
    }
  }
  return detail ? flat(detail) : null;
}

function instant(ms: number): string {
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return String(ms);
  return date.toLocaleString(dateLocale(), { dateStyle: 'short', timeStyle: 'short' });
}

/** As the server writes a free text into a sentence: one line, no closing full stop. */
function flat(text: string): string {
  return text.split(/\s+/).filter(Boolean).join(' ').replace(/\.+$/, '');
}

function cause(code: string): string {
  return t(`cause.${code}`);
}

/** « parce que » and its cause, elided before the causes that open on a vowel (« il », « un »). */
function because(code: string): string {
  const phrase = cause(code);
  return t(/^[aeiou]/.test(phrase) ? 'why.because.elided' : 'why.because', { cause: phrase });
}

function untilOf(why: Extract<Why, { code: 'frozen' }>): string {
  const parts: string[] = [];
  const cards = why.until_cards;
  if (cards.length > 0) {
    parts.push(t(cards.length === 1 ? 'why.frozen.untilCard' : 'why.frozen.untilCards', { list: cards.join(', ') }));
  }
  if (why.until_request != null) parts.push(t('why.frozen.untilRequest', { id: why.until_request }));
  return parts.length ? t('why.frozen.until', { what: parts.join(t('why.frozen.and')) }) : '';
}

/** The key of the sentence for this reason, and the values its places take. */
function parts(why: Why, viewer?: Actor): [string, Vars] {
  switch (why.code) {
    case 'will_launch': {
      const what = t(`why.what.${why.kind}`);
      return why.role && why.instance != null
        ? ['why.text.will_launch.named', { what, who: `${why.role}-${why.instance}` }]
        : ['why.text.will_launch', { what }];
    }
    case 'merged':
      return ['why.text.merged', { sha: why.sha }];
    case 'frozen':
      return ['why.text.frozen', { by: byActor(why.by, viewer), reason: flat(why.reason), until: untilOf(why) }];
    case 'running':
      return [`why.text.running.${why.kind}`, { who: actorName(why.who), since: instant(why.since), run: why.run }];
    case 'awaiting_answer':
      return ['why.text.awaiting_answer', { request: why.request }];
    case 'assignee_acts':
    case 'reviewer_acts':
      return [`why.text.${why.code}`, { who: actorName(why.who) }];
    case 'role_unknown':
    case 'role_inactive':
      return [`why.text.${why.code}`, { role: why.role }];
    case 'no_independent_reviewer':
      return [`why.text.${why.code}`, { harness: why.author_harness }];
    case 'harness_unavailable':
      return [`why.text.${why.code}`, { harness: why.harness, detail: harnessText(why.reason, why.detail) }];
    case 'harness_suspended':
      return [
        `why.text.${why.code}`,
        {
          harness: why.harness,
          since: instant(why.since),
          because: because(why.cause),
          next: instant(why.next_trial_at),
        },
      ];
    case 'sandbox_unavailable':
    case 'project_not_ready':
      return [`why.text.${why.code}`, { detail: why.detail }];
    case 'network_rule':
      return [`why.text.${why.code}`, { role: why.role, harness: why.harness }];
    case 'role_at_cap':
      return [`why.text.${why.code}`, { role: why.role, cap: why.cap }];
    case 'board_at_cap':
      return [
        `why.text.${why.code}`,
        {
          cap: why.cap,
          cards: t(why.ahead.length === 1 ? 'why.frozen.card' : 'why.frozen.cards', {
            list: why.ahead.join(', '),
          }),
        },
      ];
    case 'retry_scheduled':
      return [`why.text.${why.code}`, { at: instant(why.at), because: because(why.after) }];
    case 'already_ran':
      return [`why.text.${why.code}`, { run: why.run, cause: cause(why.cause) }];
    case 'rework_cap_reached':
      return [`why.text.${why.code}`, { rounds: why.rounds }];
    case 'awaiting_validation':
      return [
        `why.text.awaiting_validation.${why.delegation ? 'delegation' : 'user'}`,
        { by: byActor(why.approved_by, viewer) },
      ];
    case 'awaiting_pull_request': {
      const detail = pullRequestReasonText(why.reason, why.detail);
      return detail
        ? ['why.text.awaiting_pull_request.detail', { url: why.url, detail }]
        : ['why.text.awaiting_pull_request', { url: why.url }];
    }
    case 'merge_queued':
      return [`why.text.${why.code}`, { behind: why.behind }];
    default:
      return [`why.text.${why.code}`, {}];
  }
}

/** The reason of a card in the language of the page; the server's English sentence when the page has no text for it. */
export function whyText(why: Why, sentence: string, viewer?: Actor): string {
  const [key, vars] = parts(why, viewer);
  const text = t(key, vars);
  if (text === key) return sentence;
  // A reason that ends its own sentence takes no full stop after its mark.
  return why.code === 'frozen' && /[?!…]$/.test(String(vars.reason)) ? text.replace(/\.$/, '') : text;
}
