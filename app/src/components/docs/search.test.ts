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
});
