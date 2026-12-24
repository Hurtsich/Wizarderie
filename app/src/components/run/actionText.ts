import type { Action, Doing, Run } from '../../api/types';
import { t } from '../../i18n';
import { visible } from '../../lib/visible';

/** What an action is, in the words of `area` (`live` or `thread`), and what it bears on, when there is something. */
export function actionText(area: 'live' | 'thread', action: Action): { label: string; about: string | null } {
  switch (action.action) {
    case 'runs': {
      const about = visible(action.about ?? action.command.split('\n')[0]);
      return { label: t(`${area}.${action.purpose ?? 'runs'}`), about };
    }
    case 'reads':
    case 'edits':
      return { label: t(`${area}.${action.action}`), about: visible(action.path) };
    case 'searches':
      return { label: t(`${area}.searches`), about: visible(action.pattern) };
    case 'browses':
      return { label: t(`${area}.browses`), about: visible(action.what) };
    case 'uses':
      return { label: t(`${area}.uses`), about: visible(action.tool) };
  }
}

/** What a run is at, as a verb and what it bears on: « modifies cart.py ». */
export function doingText(doing: Doing, kind: Run['kind']): { text: string; whole: string } {
  if (doing.kind !== 'does') {
    const text = t(kind === 'merge' ? 'live.merges' : `live.${doing.kind}`);
    return { text, whole: text };
  }
  const { label, about } = actionText('live', doing);
  // What a line of tests or a commit runs is in the thread: here the verb says it all.
  if (doing.action === 'runs' && doing.purpose) return { text: label, whole: `${label} — ${about}` };
  const name = 'path' in doing ? (about ?? '').split('/').pop() : about;
  return { text: `${label} ${name}`, whole: `${label} ${about}` };
}
