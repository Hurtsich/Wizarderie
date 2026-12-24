import { describe, expect, it } from 'vitest';
import { GUIDE_ORDER, pageOf, pagesFor, REFERENCE_ORDER } from './pages';

describe('pages', () => {
  it('t02_lists_guide_pages_in_order_then_the_ten_reference_pages', () => {
    for (const language of ['en', 'fr'] as const) {
      const pages = pagesFor(language);
      const guide = pages.filter((p) => p.section === 'guide');
      const reference = pages.filter((p) => p.section === 'reference');

      expect(guide.length).toBeGreaterThan(0);
      expect(guide.every((p) => p.language === language)).toBe(true);
      const expectedGuideOrder = GUIDE_ORDER.filter((id) => guide.some((p) => p.id === id));
      expect(guide.map((p) => p.id)).toEqual(expectedGuideOrder);

      expect(reference.map((p) => p.id)).toEqual(REFERENCE_ORDER.map((rel) => `reference/${rel}`));
      expect(reference.every((p) => p.language === 'en')).toBe(true);
    }
  });

  it('t02_uses_ids_without_language_or_extension_and_returns_undefined_for_unknown', () => {
    expect(pageOf('index', 'en')?.section).toBe('guide');
    expect(pageOf('index', 'fr')?.section).toBe('guide');
    expect(pageOf('reference/cli', 'fr')?.id).toBe('reference/cli');
    expect(pageOf('reference/harnesses/hermes', 'en')?.id).toBe('reference/harnesses/hermes');
    expect(pageOf('does-not-exist', 'en')).toBeUndefined();
  });

  it('strips_inline_markdown_from_extracted_titles_while_keeping_page_markdown', () => {
    const agy = pageOf('reference/harnesses/agy', 'en');
    expect(agy?.title).toBe('The Antigravity (agy) adapter');
    expect(agy?.text).toContain('# The Antigravity (`agy`) adapter');

    for (const language of ['en', 'fr'] as const) {
      for (const page of pagesFor(language)) {
        expect(page.title, page.id).not.toMatch(/[`*]/);
      }
    }
  });
});
