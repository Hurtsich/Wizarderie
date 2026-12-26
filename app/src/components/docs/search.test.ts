import { describe, expect, it } from 'vitest';
import type { DocPage } from './pages';
import { search } from './search';

function page(id: string, title: string, text: string): DocPage {
  return { id, section: 'guide', title, text, language: 'en' };
}

describe('search', () => {
  it('t03_requires_at_least_two_characters', () => {
    const pages = [page('a', 'Alpha', 'Alpha content')];
    expect(search(pages, '')).toEqual([]);
    expect(search(pages, 'a')).toEqual([]);
    expect(search(pages, ' a ')).toEqual([]);
    expect(search(pages, 'al')).toHaveLength(1);
  });

  it('t03_requires_all_words_and_ignores_case_and_accents', () => {
    const pages = [
      page('net', 'Configuration', 'Accès réseau pour les agents.\nDeuxième ligne.'),
      page('only-one', 'Other', 'Accès sans suite.'),
    ];
    expect(search(pages, 'reseau agents')).toEqual([
      {
        page: 'net',
        title: 'Configuration',
        excerpt: 'Accès réseau pour les agents.',
      },
    ]);
  });

  it('t03_orders_title_hits_before_text_hits_and_caps_at_twenty', () => {
    const pages: DocPage[] = [];
    for (let i = 0; i < 25; i++) {
      pages.push(page(`text-${i}`, `Page ${i}`, 'Contains worktree here.'));
    }
    pages.push(page('title-hit', 'Worktree guide', 'Body without keyword.'));

    const hits = search(pages, 'worktree');
    expect(hits).toHaveLength(20);
    expect(hits[0].page).toBe('title-hit');
  });

  it('strips_inline_markdown_from_excerpts', () => {
    const pages = [
      page(
        'cli',
        'Command line',
        'See `wzdr setup` and **important** [links](workflow.md) for *more*.',
      ),
      page('title-md', 'Setup guide', 'Run `wzdr setup` with **--lead** [here](cli.md).'),
    ];

    expect(search(pages, 'important')).toEqual([
      {
        page: 'cli',
        title: 'Command line',
        excerpt: 'See wzdr setup and important links for more.',
      },
    ]);
    expect(search(pages, 'setup guide')).toEqual([
      {
        page: 'title-md',
        title: 'Setup guide',
        excerpt: 'Run wzdr setup with --lead here.',
      },
    ]);
  });

  it('t03_a_table_row_is_read_without_its_pipes', () => {
    const pages = [
      page(
        'runs',
        'Runs',
        [
          '# Runs',
          '',
          '| State | What it means |',
          '|:------|--------------:|',
          '| `stuck` | the agent **waits** on a \\| b |',
        ].join('\n'),
      ),
    ];
    expect(search(pages, 'stuck')[0].excerpt).toBe('stuck · the agent waits on a | b');
    expect(search(pages, 'state means')[0].excerpt).toBe('State · What it means');
  });

  it('t03_list_heading_and_quote_markers_are_left_out', () => {
    const lines = ['- apple', '* banana *ripe*', '+ cherry', '12. damson', '3) elder', '- [x] fig', '> - grape', '### hazel', '--lead names it'];
    const pages = [page('a', 'Alpha', lines.join('\n'))];
    const excerptOf = (word: string) => search(pages, word)[0].excerpt;
    expect(
      ['apple', 'banana', 'cherry', 'damson', 'elder', 'fig', 'grape', 'hazel', 'names'].map(excerptOf),
    ).toEqual(['apple', 'banana ripe', 'cherry', 'damson', 'elder', 'fig', 'grape', 'hazel', '--lead names it']);
  });

  it('t03_a_page_found_by_its_title_shows_its_first_prose', () => {
    const text = ['# Commands', '## All of them', '| Command | Does |', '|---|---|', '- one', '```sh', 'wzdr up', '```', 'Every action has a command.'].join('\n');
    expect(search([page('c', 'Commands', text)], 'commands')[0].excerpt).toBe('Every action has a command.');
    const listOnly = '# Commands\n\n---\n\n- only a list';
    expect(search([page('c', 'Commands', listOnly)], 'commands')[0].excerpt).toBe('only a list');
  });

  it('t03_code_keeps_its_characters_and_its_fence_is_never_shown', () => {
    const text = 'Run it.\n\n```sh\n# list the runs\nwzdr run list | grep stuck\n```';
    const pages = [page('c', 'Alpha', text)];
    expect(search(pages, 'grep')[0].excerpt).toBe('wzdr run list | grep stuck');
    expect(search(pages, 'list the runs')[0].excerpt).toBe('# list the runs');
    expect(search(pages, '```sh')[0].excerpt).toBe('Run it.');
  });

  it('t03_a_figure_block_and_a_table_separator_are_never_shown', () => {
    const text = ['Read the drawing.', '', '```figure', 'harnesses-schema', '```', '', '| Name |', '|------|'].join('\n');
    const pages = [page('h', 'Alpha', text)];
    expect(search(pages, 'harnesses')[0].excerpt).toBe('Read the drawing.');
    expect(search(pages, '---')[0].excerpt).toBe('Read the drawing.');
  });

  it('t03_an_image_is_read_by_its_text_and_is_no_first_sentence', () => {
    const pages = [page('h', 'Home', '# Home\n\n![The board](../../html/images/en/board.webp)\n\nWhat waits for you.')];
    expect(search(pages, 'board')[0].excerpt).toBe('The board');
    expect(search(pages, 'home')[0].excerpt).toBe('What waits for you.');
  });

  it('t03_a_shorter_or_named_fence_inside_code_does_not_close_it', () => {
    const text = ['````markdown', '```', '# kept', '````sh', '# also kept', '````', '## Out'].join('\n');
    const pages = [page('c', 'Alpha', text)];
    expect(search(pages, 'kept')[0].excerpt).toBe('# kept');
    expect(search(pages, 'also')[0].excerpt).toBe('# also kept');
    expect(search(pages, 'out')[0].excerpt).toBe('Out');
  });
});
