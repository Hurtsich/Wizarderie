import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Actor, CardChanges, ChangedFile, ChangeSet, FileLines } from '../../api/types';
import { setLocale } from '../../i18n';
import { Changes } from './Changes';
import { SLICE } from './FileLines';

const HOSTILE = '<script>alert(1)</script>';

const file = (path: string, over: Partial<ChangedFile> = {}): ChangedFile => ({
  path,
  from: null,
  kind: 'modified',
  added: 2,
  removed: 1,
  ...over,
});

const set = (files: ChangedFile[], over: Partial<ChangeSet> = {}): ChangeSet => ({
  base: 'a'.repeat(40),
  head: 'b'.repeat(40),
  commits: [{ sha: 'c0ffee1'.padEnd(40, '0'), subject: 'Total the cart', author: 'worker-1', at: 1_700_000_000_000 }],
  commit_count: 1,
  files,
  file_count: files.length,
  added: 2,
  removed: 1,
  ...over,
});

const branch = (files: ChangedFile[], over: Partial<ChangeSet> = {}): CardChanges => ({
  state: 'branch',
  ...set(files, over),
});

/** Draws the section over a server that answers `changes`, and `lines` for whatever file is asked. */
function show(
  changes: CardChanges,
  { lines, actor, working }: { lines?: FileLines; actor?: Actor; working?: boolean } = {},
) {
  const asked: string[] = [];
  const now = { changes, lines };
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      asked.push(url);
      return new Response(JSON.stringify(url.includes('/changes/file') ? now.lines : now.changes));
    }),
  );
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const { container } = render(
    <QueryClientProvider client={client}>
      <Changes card={7} actor={actor ?? { type: 'human' }} working={working ?? false} />
    </QueryClientProvider>,
  );
  /** The server's next answers, read as an event of the card makes the page do it. */
  const next = (answers: Partial<typeof now>) => {
    Object.assign(now, answers);
    return client.invalidateQueries({ queryKey: ['card', 7, 'changes'] });
  };
  return { asked, container, next };
}

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  setLocale('en');
});

describe('Changes', () => {
  it('t01_the_commits_the_files_and_the_lines_of_one_are_read_on_the_card', async () => {
    const { asked } = show(branch([file('cart.py'), file('new.txt', { kind: 'added', added: 3, removed: 0 })]), {
      lines: {
        state: 'lines',
        cut: false,
        hunks: [
          { old_start: 4, new_start: 4, heading: 'def total(cart):', lines: [' keep', '-    return 0', '+    return 1', '+# end', '\\ No newline'] },
        ],
      },
    });
    const files = await screen.findByRole('list', { name: 'Changed files' });
    expect(within(files).getAllByRole('listitem').map((li) => li.textContent)).toEqual([
      'cart.pylines added: 2, removed: 1+2 −1',
      'new.txtnewlines added: 3, removed: 0+3 −0',
    ]);
    expect(screen.getByRole('list', { name: 'Commits' }).textContent).toContain('c0ffee1Total the cart');
    // The lines of a file are asked when it is unfolded, not before.
    expect(asked.filter((url) => url.includes('/file'))).toEqual([]);

    const button = within(files).getByRole('button', { name: /cart\.py/ });
    expect(button.getAttribute('aria-expanded')).toBe('false');
    fireEvent.click(button);
    await screen.findByText('return 1', { exact: false });
    expect(button.getAttribute('aria-expanded')).toBe('true');
    const linesAsked = asked.filter((url) => url.includes('/file'));
    expect(linesAsked.length).toBe(1);
    expect(linesAsked[0]).toMatch(/\/api\/cards\/7\/changes\/file\?path=cart\.py$/);
    const lines = [...document.querySelectorAll('[data-line]')].map((line) => [
      line.getAttribute('data-line'),
      line.textContent,
    ]);
    expect(lines).toEqual([
      ['same', '4 keep'],
      ['removed', '5−removed:     return 0'],
      ['added', '5+added:     return 1'],
      ['added', '6+added: # end'],
    ]);
    expect(screen.getByText('No newline at the end of the file')).toBeTruthy();
  });

  it('t04_a_hostile_name_a_hostile_line_and_a_hostile_commit_are_text', async () => {
    const { container } = show(
      branch([file(`${HOSTILE}.js`, { from: 'src/\u202egpj.exe', kind: 'renamed' })], {
        commits: [{ sha: 'd'.repeat(40), subject: HOSTILE, author: HOSTILE, at: 1 }],
      }),
      {
        lines: {
          state: 'lines',
          cut: false,
          hunks: [{ old_start: 3, new_start: 3, heading: HOSTILE, lines: [`+${HOSTILE}`, '+a\u202eb\r'] }],
        },
      },
    );
    fireEvent.click(await screen.findByRole('button', { name: /script/ }));
    await waitFor(() => expect(container.querySelectorAll('[data-line]').length).toBe(2));
    expect(container.querySelector('script')).toBeNull();
    // Its name, its commit, the heading of its lines and one of them.
    expect(container.textContent?.split(HOSTILE).length).toBe(5);
    // What would turn the text around is told, not obeyed.
    expect(container.textContent).not.toContain('\u202e');
    expect(container.textContent).toContain('src/⟨U+202E⟩gpj.exe → ');
    expect(container.textContent).toContain('a⟨U+202E⟩b␍');
  });

  it('t03_a_long_file_is_drawn_a_slice_at_a_time', async () => {
    const { container } = show(branch([file('big.txt', { kind: 'added', added: 5000, removed: 0 })]), {
      lines: {
        state: 'lines',
        cut: true,
        hunks: [{ old_start: 0, new_start: 1, heading: '', lines: Array.from({ length: 5000 }, (_, i) => `+${i}`) }],
      },
    });
    fireEvent.click(await screen.findByRole('button', { name: /big\.txt/ }));
    const more = await screen.findByRole('button', { name: `Show ${SLICE} more lines (${5000 - SLICE} left)` });
    expect(container.querySelectorAll('[data-line]').length).toBe(SLICE);
    expect(container.textContent).toContain('git diff aaaaaaaaaa bbbbbbbbbb');
    fireEvent.click(more);
    expect(container.querySelectorAll('[data-line]').length).toBe(2 * SLICE);
    // The file's first line: nothing is left out before it.
    expect(container.textContent).not.toContain('⋯');
  });

  it('t01_an_open_file_is_read_again_when_the_branch_moves_and_only_then', async () => {
    const lines = (text: string): FileLines => ({
      state: 'lines',
      cut: false,
      hunks: [{ old_start: 0, new_start: 1, heading: '', lines: [`+${text}`] }],
    });
    const { asked, container, next } = show(branch([file('cart.py')]), { lines: lines('first') });
    const readings = () => asked.filter((url) => url.includes('/file')).length;
    fireEvent.click(await screen.findByRole('button', { name: /cart\.py/ }));
    await screen.findByText('first');
    await next({});
    expect(readings()).toBe(1);
    await next({ changes: branch([file('cart.py')], { head: 'd'.repeat(40) }), lines: lines('second') });
    await screen.findByText('second');
    expect(readings()).toBe(2);
    expect(container.textContent).not.toContain('first');
  });

  it('t03_many_files_and_many_commits_are_folded_until_asked', async () => {
    const files = Array.from({ length: 40 }, (_, i) => file(`f${i}.txt`));
    const commits = Array.from({ length: 12 }, (_, i) => ({ sha: `${i}`.padStart(40, '0'), subject: `step ${i}`, author: 'w', at: 1 }));
    const { container } = show(branch(files, { file_count: 320, commits, commit_count: 60 }));
    fireEvent.click(await screen.findByRole('button', { name: 'Show all 40 files' }));
    expect(container.querySelectorAll('[data-file]').length).toBe(40);
    expect(container.textContent).toContain('Other files, not listed: 280.');
    expect(container.textContent).not.toContain('step 0');
    expect(container.textContent).toContain('step 11');
    fireEvent.click(screen.getByRole('button', { name: 'Show all 12 commits' }));
    expect(container.textContent).toContain('step 0');
    expect(container.textContent).toContain('Older commits, not listed: 48.');
  });

  it.each<[FileLines, string]>([
    [{ state: 'binary' }, 'A binary or very large file'],
    [{ state: 'no_line' }, 'No line changes'],
    [{ state: 'absent' }, 'Git has no more lines to show'],
  ])('t01_a_file_without_lines_says_why_%j', async (lines, sentence) => {
    const { container } = show(branch([file('logo.png', { added: null, removed: null })]), { lines });
    expect((await screen.findByRole('button', { name: /logo\.png/ })).textContent).toContain('no lines');
    fireEvent.click(screen.getByRole('button', { name: /logo\.png/ }));
    await waitFor(() => expect(container.textContent).toContain(sentence));
    expect(container.querySelector('[role="alert"]')).toBeNull();
  });

  it.each<[CardChanges, string]>([
    [branch([], { commits: [], commit_count: 0 }), 'No commit on the card’s branch yet.'],
    [{ state: 'nothing' }, 'nothing of its own'],
    [{ state: 'gone', branch: 'card/7' }, 'The branch card/7 is not in the repository any more'],
    [{ state: 'unreadable', detail: 'not a git repository' }, 'Git could not read these changes: not a git repository'],
    [{ state: 'merged', last_only: false, ...set([file('cart.py')]) }, 'What the merge brought to the main branch.'],
    [{ state: 'merged', last_only: true, ...set([file('cart.py')]) }, 'only its last commit is shown'],
  ])('t01_each_state_is_a_sentence_%j', async (changes, sentence) => {
    const { container } = show(changes);
    await waitFor(() => expect(container.textContent).toContain(sentence));
  });

  it('t01_a_card_without_work_shows_nothing_and_an_agent_asks_nothing', async () => {
    const none = show({ state: 'none' });
    await waitFor(() => expect(none.asked.length).toBe(1));
    expect(none.container.textContent).toBe('');
    cleanup();
    const agent = show(branch([file('cart.py')]), {
      actor: { type: 'agent', run: 1, card: 7, kind: 'review', role: 'qc', instance: 1 } as Actor,
    });
    // Whatever the page asks when it is drawn has left once this returns.
    await act(async () => {});
    expect(agent.asked).toEqual([]);
    expect(agent.container.textContent).toBe('');
  });

  it('t01_a_branch_at_work_says_so_in_french_too', async () => {
    setLocale('fr');
    const { container } = show(branch([file('cart.py')]), { working: true });
    await waitFor(() => expect(container.textContent).toContain('Un agent y travaille'));
    expect(container.textContent).toContain('1 commit1 fichier');
  });
});
