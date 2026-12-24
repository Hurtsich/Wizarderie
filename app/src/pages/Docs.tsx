import { useEffect, useMemo, useState } from 'react';
import { useLocation, useNavigate, useParams } from 'react-router';
import { Contents, extractHeadings } from '../components/docs/Contents';
import { PhoneFold } from '../components/PhoneFold';
import { DocMarkdown } from '../components/docs/DocMarkdown';
import { pageOf, pagesFor, type DocPage } from '../components/docs/pages';
import { search } from '../components/docs/search';
import { t, useLocale } from '../i18n';

export function Docs() {
  const locale = useLocale();
  const navigate = useNavigate();
  const location = useLocation();
  const params = useParams();
  const requestedId = (params['*'] ?? '').replace(/^\/+|\/+$/g, '');

  const pages = useMemo(() => pagesFor(locale), [locale]);
  const guidePages = useMemo(() => pages.filter((p) => p.section === 'guide'), [pages]);
  const referencePages = useMemo(() => pages.filter((p) => p.section === 'reference'), [pages]);

  const [query, setQuery] = useState('');

  const page: DocPage | undefined = useMemo(() => {
    if (!requestedId) return guidePages[0] ?? pages[0];
    const direct = pageOf(requestedId, locale);
    if (direct) return direct;
    // When switching language on a guide page that has no twin in the target language, go to the guide's first.
    const other = pageOf(requestedId, locale === 'en' ? 'fr' : 'en');
    if (other) return guidePages[0] ?? pages[0];
    return undefined;
  }, [requestedId, locale, guidePages, pages]);

  const hits = useMemo(() => search(pages, query), [pages, query]);
  const headings = useMemo(() => (page ? extractHeadings(page.text) : []), [page]);

  useEffect(() => {
    const anchor = location.hash ? location.hash.slice(1) : '';
    if (!anchor) return;
    const el = document.getElementById(anchor);
    el?.scrollIntoView?.();
  }, [location.pathname, location.hash]);

  const openPage = (id: string, anchor?: string) => {
    const hash = anchor ? `#${anchor}` : '';
    void navigate(`/docs/${id}${hash}`);
    if (anchor) {
      const el = document.getElementById(anchor);
      el?.scrollIntoView?.();
    }
  };

  const selectAnchor = (anchor: string) => {
    if (!page) return;
    openPage(page.id, anchor);
  };

  const guideIndex = page && page.section === 'guide' ? guidePages.findIndex((p) => p.id === page.id) : -1;
  const previousGuide = guideIndex > 0 ? guidePages[guideIndex - 1] : undefined;
  const nextGuide = guideIndex >= 0 && guideIndex < guidePages.length - 1 ? guidePages[guideIndex + 1] : undefined;

  const pageList = (
    <div className="flex flex-col gap-4">
      <div>
        <label className="sr-only" htmlFor="docs-search">
          {t('docs.searchLabel')}
        </label>
        <input
          id="docs-search"
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t('docs.searchPlaceholder')}
          className="w-full px-2.5 py-1.5 text-xs"
          style={{
            backgroundColor: 'var(--wz-bg)',
            color: 'var(--wz-text)',
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius)',
          }}
        />
      </div>

      {query.trim().length >= 2 ? (
        <div className="flex flex-col gap-1.5">
          {hits.length === 0 ? (
            <p className="text-xs" style={{ color: 'var(--wz-text-muted)' }}>
              {t('docs.noResults')}
            </p>
          ) : (
            <ul className="flex flex-col gap-1.5">
              {hits.map((hit) => (
                <li key={hit.page}>
                  <button
                    type="button"
                    onClick={() => {
                      setQuery('');
                      openPage(hit.page);
                    }}
                    className="flex w-full cursor-pointer flex-col gap-0.5 px-2 py-1.5 text-left"
                    style={{
                      backgroundColor: 'var(--wz-surface-muted)',
                      borderRadius: 'var(--wz-radius-sm)',
                    }}
                  >
                    <span className="text-xs font-semibold" style={{ color: 'var(--wz-accent)' }}>
                      {hit.title}
                    </span>
                    <span className="line-clamp-2 text-xs" style={{ color: 'var(--wz-text-muted)' }}>
                      {hit.excerpt}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : (
        <PhoneFold label={t('docs.pages')} closeOn={location.pathname}>
          <nav aria-label={t('docs.pages')} className="flex flex-col gap-4">
            <div>
              <h2
                className="mb-1.5 text-xs font-semibold uppercase tracking-wide"
                style={{ color: 'var(--wz-text-muted)' }}
              >
                {t('docs.guide')}
              </h2>
              <ul className="flex flex-col gap-0.5">
                {guidePages.map((item) => {
                  const active = page?.id === item.id;
                  return (
                    <li key={item.id}>
                      <button
                        type="button"
                        onClick={() => openPage(item.id)}
                        aria-current={active ? 'page' : undefined}
                        className="w-full cursor-pointer px-2 py-1 text-left text-xs font-medium"
                        style={{
                          backgroundColor: active ? 'var(--wz-accent-soft)' : 'transparent',
                          color: active ? 'var(--wz-accent)' : 'var(--wz-text)',
                          borderRadius: 'var(--wz-radius-sm)',
                        }}
                      >
                        {item.title}
                      </button>
                    </li>
                  );
                })}
              </ul>
            </div>

            <div>
              <h2
                className="mb-1.5 text-xs font-semibold uppercase tracking-wide"
                style={{ color: 'var(--wz-text-muted)' }}
              >
                {t('docs.reference')}
              </h2>
              <ul className="flex flex-col gap-0.5">
                {referencePages.map((item) => {
                  const active = page?.id === item.id;
                  return (
                    <li key={item.id}>
                      <button
                        type="button"
                        onClick={() => openPage(item.id)}
                        aria-current={active ? 'page' : undefined}
                        className="w-full cursor-pointer px-2 py-1 text-left text-xs font-medium"
                        style={{
                          backgroundColor: active ? 'var(--wz-accent-soft)' : 'transparent',
                          color: active ? 'var(--wz-accent)' : 'var(--wz-text)',
                          borderRadius: 'var(--wz-radius-sm)',
                        }}
                      >
                        {item.title}
                      </button>
                    </li>
                  );
                })}
              </ul>
            </div>
          </nav>
        </PhoneFold>
      )}
    </div>
  );

  return (
    <main data-page="docs" className="mx-auto w-full max-w-7xl flex-1 p-4 lg:p-6">
      <div className="flex flex-col gap-6 lg:grid lg:grid-cols-[15rem_minmax(0,1fr)_13rem] lg:items-start">
        <aside
          className="p-3"
          style={{
            backgroundColor: 'var(--wz-surface)',
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius-lg)',
          }}
        >
          {pageList}
        </aside>

        {headings.length > 0 ? (
          <div
            className="p-3 lg:hidden"
            style={{
              backgroundColor: 'var(--wz-surface)',
              border: '1px solid var(--wz-border)',
              borderRadius: 'var(--wz-radius-lg)',
            }}
          >
            <PhoneFold label={t('docs.contents')} closeOn={location.pathname + location.hash}>
              <Contents headings={headings} onSelect={selectAnchor} />
            </PhoneFold>
          </div>
        ) : null}

        <article
          className="min-w-0 p-5 lg:p-6"
          style={{
            backgroundColor: 'var(--wz-surface)',
            border: '1px solid var(--wz-border)',
            borderRadius: 'var(--wz-radius-lg)',
          }}
        >
          {page ? (
            <>
              {page.section === 'reference' ? (
                <p
                  className="mb-4 px-3 py-1.5 text-xs"
                  style={{
                    backgroundColor: 'var(--wz-surface-muted)',
                    color: 'var(--wz-text-muted)',
                    borderRadius: 'var(--wz-radius)',
                  }}
                >
                  {t('docs.referenceNotice')}
                </p>
              ) : null}
              <DocMarkdown page={page} onNavigate={openPage} />
              {page.section === 'guide' && (previousGuide || nextGuide) ? (
                <nav
                  aria-label={t('docs.guide')}
                  className="mt-8 flex items-center justify-between gap-4 border-t pt-4 text-xs"
                  style={{ borderColor: 'var(--wz-border)' }}
                >
                  <div>
                    {previousGuide ? (
                      <button
                        type="button"
                        onClick={() => openPage(previousGuide.id)}
                        className="cursor-pointer font-medium hover:underline"
                        style={{ color: 'var(--wz-accent)' }}
                      >
                        {t('docs.previousPage', { title: previousGuide.title })}
                      </button>
                    ) : null}
                  </div>
                  <div>
                    {nextGuide ? (
                      <button
                        type="button"
                        onClick={() => openPage(nextGuide.id)}
                        className="cursor-pointer font-medium hover:underline"
                        style={{ color: 'var(--wz-accent)' }}
                      >
                        {t('docs.nextPage', { title: nextGuide.title })}
                      </button>
                    ) : null}
                  </div>
                </nav>
              ) : null}
            </>
          ) : (
            <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }}>
              {t('docs.notFound')}
            </p>
          )}
        </article>

        <aside className="hidden lg:sticky lg:top-4 lg:block">
          <Contents headings={headings} onSelect={selectAnchor} />
        </aside>
      </div>
    </main>
  );
}
