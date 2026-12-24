import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLocale } from '../i18n';
import { commentText } from './systemText';

const URL = 'https://forge.invalid/o/r/pull/3';

/** The bodies as `crates/wzdr-store` writes them. */
const WRITTEN: [string, string][] = [
  ["The merge failed: the project's check failed.", 'La fusion a échoué : la vérification du projet a échoué.'],
  [
    'The merge failed: the branch conflicts with the main branch.\n\n```\nCONFLICT in a.txt\n```',
    'La fusion a échoué : la branche est en conflit avec la branche principale.\n\n```\nCONFLICT in a.txt\n```',
  ],
  [
    'The card is merged. Its worktree `.worktrees/card-4` and its branch are kept: they hold work the merge did not take, or git could not say that they hold none. Take out of them what you want to keep. Once nothing there is uncommitted and `card/4` has no commit of its own, the next merge or start removes them.',
    'La carte est fusionnée.',
  ],
  [
    'The card is archived. Its worktree `.worktrees/card-4` and its branch are kept: the worktree holds uncommitted work, or git could not say that it holds none. Take out of it what you want to keep. Once nothing there is uncommitted, the next merge or start removes the worktree; the branch `card/4` stays.',
    'La carte est archivée.',
  ],
  [
    'The clean-up of this card failed. Its private object store is deleted only once what the repository needs of it is packed there: keep `.worktrees/card-4` and the store until then. The next merge or start tries again. The error:\nfatal: bad object',
    'fatal: bad object',
  ],
  [
    `The card left its validation while its pull request was being opened. The pull request is open on the forge, and can still be merged there: ${URL}`,
    URL,
  ],
  [`The card is reopened. Its pull request is still open on the forge, and can still be merged there: ${URL}`, URL],
];

describe('the comments of the system', () => {
  beforeEach(() => setLocale('fr'));
  afterEach(() => setLocale('en'));

  it('are_said_in_the_page_s_language', () => {
    for (const [written, said] of WRITTEN) {
      const shown = commentText('system', written);
      expect(shown, written).toContain(said);
      expect(shown, written).not.toMatch(/\b(The|merge failed|is kept|are kept)\b/);
    }
  });

  it('leaves_what_a_person_or_an_agent_wrote_and_what_it_does_not_know', () => {
    const written = "The merge failed: the project's check failed.";
    expect(commentText('worker-1', written)).toBe(written);
    expect(commentText('system', 'A sentence of a newer board.')).toBe('A sentence of a newer board.');
  });
});
