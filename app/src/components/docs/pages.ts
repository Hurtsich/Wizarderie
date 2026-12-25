export type DocSection = 'guide' | 'reference';

export interface DocPage {
  id: string;
  section: DocSection;
  title: string;
  text: string;
  language: 'en' | 'fr';
}

export const GUIDE_ORDER = [
  'index',
  'first-steps',
  'concepts',
  'roles-and-review',
  'runs',
  'asking-you',
  'worktrees-and-merge',
  'projects',
  'screens',
  'commands',
  'settings-and-operations',
  'configuration',
  'harnesses',
  'security',
  'extending',
  'upgrading',
] as const;

export const REFERENCE_ORDER = [
  'workflow',
  'cli',
  'deliverables',
  'security',
  'upgrading',
  'macos',
  'harnesses/claude-code',
  'harnesses/hermes',
  'harnesses/agy',
  'harnesses/README',
] as const;

const guideModules = import.meta.glob('../../../../docs/guide/*/*.md', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const referenceModules = import.meta.glob(
  [
    '../../../../docs/workflow.md',
    '../../../../docs/cli.md',
    '../../../../docs/deliverables.md',
    '../../../../docs/security.md',
    '../../../../docs/upgrading.md',
    '../../../../docs/macos.md',
    '../../../../docs/harnesses/claude-code.md',
    '../../../../docs/harnesses/hermes.md',
    '../../../../docs/harnesses/agy.md',
    '../../../../docs/harnesses/README.md',
  ],
  {
    query: '?raw',
    import: 'default',
    eager: true,
  },
) as Record<string, string>;

export function stripInlineMarkdown(text: string): string {
  return text
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/\*\*([^*]+)\*\*/g, '$1')
    .replace(/\*([^*]+)\*/g, '$1')
    .trim();
}

function extractTitle(markdown: string, fallback: string): string {
  const match = /^#\s+(.+?)\s*$/m.exec(markdown);
  return match ? stripInlineMarkdown(match[1]) : fallback;
}

function buildGuidePages(language: 'en' | 'fr'): DocPage[] {
  const bySlug = new Map<string, DocPage>();
  const prefix = `../../../../docs/guide/${language}/`;
  for (const [filePath, text] of Object.entries(guideModules)) {
    if (!filePath.startsWith(prefix) || !filePath.endsWith('.md')) continue;
    const id = filePath.slice(prefix.length, -'.md'.length);
    bySlug.set(id, {
      id,
      section: 'guide',
      title: extractTitle(text, id),
      text,
      language,
    });
  }

  const ordered: DocPage[] = [];
  for (const id of GUIDE_ORDER) {
    const page = bySlug.get(id);
    if (page) {
      ordered.push(page);
      bySlug.delete(id);
    }
  }
  for (const id of [...bySlug.keys()].sort()) {
    const page = bySlug.get(id);
    if (page) ordered.push(page);
  }
  return ordered;
}

function buildReferencePages(): DocPage[] {
  const byRel = new Map<string, DocPage>();
  const prefix = '../../../../docs/';
  for (const [filePath, text] of Object.entries(referenceModules)) {
    if (!filePath.startsWith(prefix) || !filePath.endsWith('.md')) continue;
    const rel = filePath.slice(prefix.length, -'.md'.length);
    const id = `reference/${rel}`;
    byRel.set(rel, {
      id,
      section: 'reference',
      title: extractTitle(text, id),
      text,
      language: 'en',
    });
  }

  const ordered: DocPage[] = [];
  for (const rel of REFERENCE_ORDER) {
    const page = byRel.get(rel);
    if (page) ordered.push(page);
  }
  return ordered;
}

const REFERENCE_PAGES = buildReferencePages();
const PAGES_BY_LANGUAGE: Record<'en' | 'fr', DocPage[]> = {
  en: [...buildGuidePages('en'), ...REFERENCE_PAGES],
  fr: [...buildGuidePages('fr'), ...REFERENCE_PAGES],
};

/** The guide's pages of `language` in the order of §5, then the reference (English whatever the language). */
export function pagesFor(language: 'en' | 'fr'): DocPage[] {
  return PAGES_BY_LANGUAGE[language];
}

export function pageOf(id: string, language: 'en' | 'fr'): DocPage | undefined {
  return PAGES_BY_LANGUAGE[language].find((page) => page.id === id);
}

/**
 * Resolves a Markdown link relative to `currentPage` against the bundled documentation pages.
 * Returns `null` for external URLs or links to repository files outside the documentation tab.
 */
export function resolveDocLink(
  currentPage: DocPage,
  href: string,
  language: 'en' | 'fr',
): { page: string; anchor?: string } | null {
  if (!href || /^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith('//')) {
    return null;
  }

  if (href.startsWith('#')) {
    const anchor = href.slice(1);
    return { page: currentPage.id, anchor: anchor || undefined };
  }

  const hashIndex = href.indexOf('#');
  const rawPath = hashIndex === -1 ? href : href.slice(0, hashIndex);
  const anchor = hashIndex === -1 ? undefined : href.slice(hashIndex + 1) || undefined;

  let repoParts: string[];
  if (rawPath.startsWith('docs/') || rawPath.startsWith('/docs/')) {
    repoParts = rawPath.replace(/^\/+/, '').split('/').filter(Boolean);
  } else {
    const baseParts =
      currentPage.section === 'guide'
        ? ['docs', 'guide', currentPage.language]
        : ['docs', ...currentPage.id.slice('reference/'.length).split('/').slice(0, -1)];
    repoParts = [...baseParts];
    for (const seg of rawPath.split('/')) {
      if (!seg || seg === '.') continue;
      if (seg === '..') {
        if (repoParts.length === 0) return null;
        repoParts.pop();
      } else {
        repoParts.push(seg);
      }
    }
  }

  const repoPath = repoParts.join('/');
  let candidateId: string | null = null;
  const guideMatch = /^docs\/guide\/(?:en|fr)\/([^/]+)\.md$/.exec(repoPath);
  if (guideMatch) {
    candidateId = guideMatch[1];
  } else {
    const refMatch = /^docs\/(.+)\.md$/.exec(repoPath);
    if (refMatch) {
      candidateId = `reference/${refMatch[1]}`;
    }
  }

  if (!candidateId) return null;
  return pageOf(candidateId, language) ? { page: candidateId, anchor } : null;
}
