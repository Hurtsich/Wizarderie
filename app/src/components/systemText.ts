/**
 * The system's comments are stored in English, which the agents read. The page says them in its own
 * language: each sentence the board writes (`crates/wzdr-store`, `runs.rs` and `cards.rs`) is known
 * here by its words, and what was printed by git or a command stays as it is. A comment that matches
 * none is shown as written.
 */
import en from '../i18n/en.json';
import { t } from '../i18n';

const WORKTREE = '`\\.worktrees/card-(\\d+)`';

type Rule = [RegExp, (found: string[]) => string | null];

function causeKey(phrase: string): string | undefined {
  return Object.entries(en).find(([key, text]) => key.startsWith('cause.') && text === phrase)?.[0];
}

const RULES: Rule[] = [
  [
    /^The merge failed: (.+?)\.(\n\n[\s\S]*)?$/,
    ([, phrase = '', facts = '']) => {
      const key = causeKey(phrase);
      return key ? t('system.mergeFailed', { cause: t(key) }) + facts : null;
    },
  ],
  [
    new RegExp(`^The card is merged\\. Its worktree ${WORKTREE} and its branch are kept:`),
    ([, id = '']) => t('system.mergedKept', { id }),
  ],
  [
    new RegExp(`^The card is archived\\. Its worktree ${WORKTREE} and its branch are kept:`),
    ([, id = '']) => t('system.archivedKept', { id }),
  ],
  [
    /^The clean-up of this card failed\.[\s\S]*?`\.worktrees\/card-(\d+)`[\s\S]*?The error:\n([\s\S]*)$/,
    ([, id = '', error = '']) => `${t('system.cleanupFailed', { id })}\n${error}`,
  ],
  [
    /^The card left its validation while its pull request was being opened\.[\s\S]*there: (\S+)$/,
    ([, url = '']) => t('system.leftWhileOpening', { url }),
  ],
  [
    /^The card is reopened\. Its pull request is still open on the forge[\s\S]*there: (\S+)$/,
    ([, url = '']) => t('system.reopenedOpen', { url }),
  ],
];

/** A comment's text as the page shows it. */
export function commentText(author: string, body: string): string {
  if (author !== 'system') return body;
  for (const [pattern, say] of RULES) {
    const found = pattern.exec(body);
    const said = found ? say(found) : null;
    if (said !== null) return said;
  }
  return body;
}
