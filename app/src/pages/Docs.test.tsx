import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLocale } from '../i18n';
import enDocs from '../i18n/en/docs.json';
import frDocs from '../i18n/fr/docs.json';
import { Docs } from './Docs';

beforeEach(() => {
  setLocale('en');
});

afterEach(() => {
  cleanup();
  window.localStorage.clear();
});

function renderDocs(initialEntry = '/docs') {
  return render(
    <MemoryRouter initialEntries={[initialEntry]}>
      <Routes>
        <Route path="/docs" element={<Docs />} />
        <Route path="/docs/*" element={<Docs />} />
      </Routes>
    </MemoryRouter>,
  );
}

describe('Docs page', () => {
  it('t04_opens_first_guide_page_with_two_groups_and_keeps_page_on_language_switch', async () => {
    renderDocs('/docs');
    expect(screen.getByRole('heading', { level: 1, name: 'wzdr guide' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: enDocs['docs.guide'] })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: enDocs['docs.reference'] })).toBeTruthy();

    setLocale('fr');
    expect(await screen.findByRole('heading', { level: 1, name: 'Guide wzdr' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: frDocs['docs.reference'] })).toBeTruthy();
  });

  it('t04_shows_english_notice_on_reference_page_and_lists_contents', () => {
    const scrollIntoView = vi.fn();
    const origGetById = document.getElementById.bind(document);
    vi.spyOn(document, 'getElementById').mockImplementation((id) => {
      const el = origGetById(id);
      if (el) {
        el.scrollIntoView = scrollIntoView;
      }
      return el;
    });

    renderDocs('/docs/reference/workflow');
    expect(screen.getByText(enDocs['docs.referenceNotice'])).toBeTruthy();

    const tocNavs = screen.getAllByRole('navigation', { name: enDocs['docs.contents'] });
    expect(tocNavs.length).toBeGreaterThan(0);
    const firstTocButton = tocNavs[0].querySelector('button');
    expect(firstTocButton).not.toBeNull();
    fireEvent.click(firstTocButton!);
    expect(scrollIntoView).toHaveBeenCalled();

    vi.restoreAllMocks();
  });
});
