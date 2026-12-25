/**
 * docs/html: the guide in English and in French and the reference, as pages that open from the disk, with no
 * server, no network and no script. Made from the same Markdown and the same figures as the « Docs » tab.
 */
import { isValidElement, type ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { Figure } from '../components/docs/figures/Figure';
import { FIGURES } from '../components/docs/figures';
import type { FigureDef } from '../components/docs/figures/types';
import { GUIDE_ORDER, REFERENCE_ORDER, stripInlineMarkdown } from '../components/docs/pages';
import { slug } from '../components/docs/slug';
import { glued, remarkGuillemets } from '../components/docs/guillemets';
import { sizeOfPicture } from '../components/docs/pictureSizes';
import type { SourcePage } from './sources';

export { SOURCES } from './sources';
export { FIGURES };

type Language = 'en' | 'fr';

export interface Site {
  /** Path under docs/html → content. */
  files: Map<string, string>;
  /** What fails the check: a page without its figures, an unknown figure, a dead anchor. */
  problems: string[];
  /** Links to files of the repository that are not pages: `[page, file]`, for the caller to look for. */
  repoLinks: Array<[string, string]>;
  /** The pictures the pages show, under docs/html: taken by `npm run screens`, not made here. */
  images: Set<string>;
}

const WORDS = {
  en: {
    lead: [
      'wzdr is a local board where your lead session writes cards and headless agents carry them out, each in its own git worktree and sandbox.',
      'Another agent reads the work, you validate it, and a merge queue is the only way into your branch.',
    ],
    entries: ['I am discovering it', 'I am using it', 'I am setting it up'],
    start: 'What wzdr is, and what it is not.',
    home: 'wzdr documentation',
    guide: 'Guide', reference: 'Reference (English)', pages: 'Pages', here: 'On this page', previous: 'Previous', next: 'Next', title: 'wzdr guide', other: 'Français', notice: 'Reference pages are in English.' },
  fr: {
    lead: [
      'wzdr est un tableau local : votre session « lead » y écrit des cartes, et des agents sans écran les réalisent, chacun dans son worktree git et son bac à sable.',
      'Un autre agent relit le travail, vous le validez, et une file de fusion est le seul chemin vers votre branche.',
    ],
    entries: ['Je découvre', 'Je m’en sers', 'Je règle'],
    start: 'Ce qu’est wzdr, et ce qu’il n’est pas.',
    home: 'Documentation de wzdr',
    guide: 'Guide', reference: 'Référence (en anglais)', pages: 'Pages', here: 'Sur cette page', previous: 'Précédent', next: 'Suivant', title: 'Guide wzdr', other: 'English', notice: 'Les pages de référence sont en anglais.' },
} as const;

/** The three ways into the guide from its front page: every page stands under one of them. */
const ENTRIES: ReadonlyArray<ReadonlyArray<string>> = [
  ['index', 'first-steps', 'concepts'],
  ['roles-and-review', 'runs', 'asking-you', 'worktrees-and-merge', 'projects', 'screens', 'commands'],
  ['settings-and-operations', 'configuration', 'harnesses', 'security', 'extending', 'upgrading'],
];

/** The front page of a language under docs/html. */
const front = (language: Language) => (language === 'en' ? 'index.html' : 'index.fr.html');

const GUIDE = /^docs\/guide\/(en|fr)\/([^/]+)\.md$/;

/** Where the page made from `path` stands under docs/html. */
function outputOf(path: string): string {
  const guide = GUIDE.exec(path);
  return guide ? `${guide[1]}/${guide[2]}.html` : `reference/${path.slice('docs/'.length, -'.md'.length)}.html`;
}

/** `to` as written in the file `from`, both from the same root. */
function relative(from: string, to: string): string {
  const a = from.split('/').slice(0, -1);
  const b = to.split('/');
  while (a.length > 0 && b.length > 1 && a[0] === b[0]) {
    a.shift();
    b.shift();
  }
  return [...a.map(() => '..'), ...b].join('/');
}

/** The path from the repository's root that `href`, written in the file `from`, points to. */
function resolve(from: string, href: string): string {
  const parts = href.startsWith('/') ? [] : from.split('/').slice(0, -1);
  for (const segment of href.split('/')) {
    if (!segment || segment === '.') continue;
    if (segment === '..') parts.pop();
    else parts.push(segment);
  }
  return parts.join('/');
}

function plain(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node);
  if (Array.isArray(node)) return node.map(plain).join('');
  if (isValidElement<{ children?: ReactNode }>(node)) return plain(node.props.children);
  return '';
}

interface Rendered {
  body: string;
  title: string;
  headings: Array<{ level: number; id: string; text: string }>;
  ids: Set<string>;
  figures: string[];
  links: Array<{ file: string; anchor: string }>;
  images: string[];
}

function render(page: SourcePage, known: Set<string>, figures: Record<string, FigureDef>): Rendered {
  const out = outputOf(page.path);
  const language: Language = GUIDE.exec(page.path)?.[1] === 'fr' ? 'fr' : 'en';
  const seen = new Map<string, number>();
  const headings: Rendered['headings'] = [];
  const ids = new Set<string>();
  const used: string[] = [];
  const links: Rendered['links'] = [];
  const images: string[] = [];

  const heading = (level: number) => (props: { children?: ReactNode }) => {
    const Tag = `h${level}` as 'h1';
    const base = slug(plain(props.children)) || 'section';
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    const id = count === 0 ? base : `${base}-${count}`;
    ids.add(id);
    headings.push({ level, id, text: glued(plain(props.children)) });
    return <Tag id={id}>{props.children}</Tag>;
  };

  const link = (href: string): string => {
    if (/^[a-z][a-z0-9+.-]*:/i.test(href)) return href;
    const [path, anchor = ''] = href.split('#');
    const target = path ? resolve(page.path, path) : page.path;
    const isPage = known.has(target);
    const file = isPage ? outputOf(target) : `../../${target}`;
    links.push({ file: isPage ? file : target, anchor: isPage ? anchor : '' });
    const written = path ? (isPage ? relative(out, file) : relative(`docs/html/${out}`, target)) : '';
    return anchor ? `${written}#${anchor}` : written;
  };

  const body = renderToStaticMarkup(
    <Markdown
      remarkPlugins={[remarkGfm, remarkGuillemets]}
      components={{
        h1: heading(1),
        h2: heading(2),
        h3: heading(3),
        h4: heading(4),
        h5: heading(5),
        h6: heading(6),
        a: ({ href, children }) => (href ? <a href={link(href)}>{children}</a> : <span>{children}</span>),
        img: ({ src, alt }) => {
          const target = resolve(page.path, String(src ?? ''));
          if (!target.startsWith('docs/html/images/')) return <span>{alt}</span>;
          images.push(target.slice('docs/html/'.length));
          const written = relative(`docs/html/${out}`, target);
          return (
            <a className="shot" href={written}>
              <img src={written} alt={alt ?? ''} {...sizeOfPicture(images[images.length - 1])} loading="lazy" />
            </a>
          );
        },
        table: ({ children }) => (
          <div className="table">
            <table>{children}</table>
          </div>
        ),
        pre: ({ children }) => {
          if (isValidElement<{ className?: string; children?: ReactNode }>(children) && children.props.className === 'language-figure') {
            const id = plain(children).trim();
            used.push(id);
            const figure = figures[id];
            return figure ? <Figure figure={figure} language={language} /> : <pre>{id}</pre>;
          }
          return <pre>{children}</pre>;
        },
      }}
    >
      {page.text}
    </Markdown>,
  );

  const first = /^#\s+(.+?)\s*$/m.exec(page.text);
  return { body: stackable(body), title: first ? glued(stripInlineMarkdown(first[1])) : page.path, headings, ids, figures: used, links, images };
}

/** Marks the tables of three columns or more, each cell with its column's name, for a narrow screen. */
function stackable(body: string): string {
  return body.replace(/<table>[\s\S]*?<\/table>/g, (table) => {
    const names = [...table.matchAll(/<th(?: [^>]*)?>([\s\S]*?)<\/th>/g)].map((m) => m[1].replace(/<[^>]*>/g, ''));
    if (names.length < 3) return table;
    const rows = table.replace(/<tr>[\s\S]*?<\/tr>/g, (row) => {
      let column = 0;
      return row.replace(/<td/g, () => `<td data-th="${names[column++]}"`);
    });
    return rows.replace('<table>', '<table class="stack">');
  });
}

/** The order of the sidebar: the listed ids first, the others by name. */
function ordered<T extends string>(ids: string[], order: readonly T[]): string[] {
  const rank = (id: string) => {
    const i = (order as readonly string[]).indexOf(id);
    return i === -1 ? order.length : i;
  };
  return [...ids].sort((a, b) => rank(a) - rank(b) || (a < b ? -1 : 1));
}

function variables(tokens: string, selector: string): string {
  const start = tokens.indexOf(`${selector} {`);
  if (start === -1) throw new Error(`tokens.css has no « ${selector} » block`);
  return tokens.slice(start + selector.length + 2, tokens.indexOf('\n}', start));
}

/** The three sheets the pages are dressed with, as text: the caller reads them (a test runner empties them). */
export interface Sheets {
  tokens: string;
  site: string;
  figures: string;
}

export function styleSheet({ tokens, site, figures }: Sheets): string {
  return [
    '/* Made by « make docs » from app/src: do not edit. */',
    `:root {${variables(tokens, ':root')}\n}`,
    `@media (prefers-color-scheme: dark) {\n:root {${variables(tokens, ":root[data-theme='dark']")}\n}\n}`,
    site,
    figures,
  ].join('\n');
}

function Shell({ out, language, title, other, nav, children }: {
  out: string;
  language: Language;
  title: string;
  other?: string;
  nav: ReactNode;
  children: ReactNode;
}) {
  const words = WORDS[language];
  return (
    <html lang={language}>
      <head>
        <meta charSet="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <meta name="color-scheme" content="light dark" />
        <title>{`${title} · wzdr`}</title>
        <link rel="stylesheet" href={relative(out, 'style.css')} />
        <link rel="icon" href="data:," />
      </head>
      <body>
        <header>
          <a className="brand" href={relative(out, front(language))}>
            {words.title}
          </a>
          {other ? (
            <a href={other} lang={language === 'en' ? 'fr' : 'en'}>
              {words.other}
            </a>
          ) : null}
        </header>
        <div className="layout">
          <div>
            <input className="menu-switch" type="checkbox" id="menu" />
            <label className="menu-label" htmlFor="menu">
              {words.pages}
            </label>
            <nav className="pages" aria-label={words.pages}>
              {nav}
            </nav>
          </div>
          <article>{children}</article>
        </div>
      </body>
    </html>
  );
}

const html = (node: ReactNode) => `<!doctype html>\n${renderToStaticMarkup(node)}\n`;

export function buildSite(sources: SourcePage[], figures: Record<string, FigureDef> = FIGURES): Site {
  const problems: string[] = [];
  const known = new Set(sources.map((page) => page.path));
  const pages = new Map(sources.map((page) => [outputOf(page.path), { source: page, ...render(page, known, figures) }]));

  const guideIds = (language: Language) =>
    ordered(
      sources.flatMap((page) => {
        const found = GUIDE.exec(page.path);
        return found && found[1] === language ? [found[2]] : [];
      }),
      GUIDE_ORDER,
    );
  const references = ordered(
    sources.filter((p) => !GUIDE.test(p.path)).map((p) => p.path.slice('docs/'.length, -'.md'.length)),
    REFERENCE_ORDER,
  );

  // Every page of the guide explains with a schema (how it is organised) and a graph (what happens).
  const used = new Set<string>();
  for (const { source, figures: ids } of pages.values()) {
    for (const id of ids) {
      used.add(id);
      if (!figures[id]) problems.push(`${source.path}: unknown figure « ${id} »`);
    }
    if (!GUIDE.test(source.path)) continue;
    const kinds = ids.map((id) => figures[id]?.kind);
    if (!kinds.includes('schema') && !kinds.includes('branches')) problems.push(`${source.path}: no schema`);
    if (!kinds.includes('flow') && !kinds.includes('sequence')) problems.push(`${source.path}: no graph`);
  }
  for (const id of Object.keys(figures)) if (!used.has(id)) problems.push(`figure « ${id} » is on no page`);
  const english = guideIds('en');
  const french = guideIds('fr');
  if (english.join() !== french.join()) problems.push(`the guide's pages differ: en ${english.join()} / fr ${french.join()}`);

  const repoLinks: Site['repoLinks'] = [];
  for (const [out, page] of pages) {
    for (const { file, anchor } of page.links) {
      const target = pages.get(file);
      if (!target) repoLinks.push([page.source.path, file]);
      else if (anchor && !target.ids.has(anchor)) problems.push(`${out}: no anchor « ${anchor} » in ${file}`);
    }
  }

  const navigation = (out: string, language: Language, here?: Rendered['headings']) => {
    const words = WORDS[language];
    const item = (file: string) => (
      <li key={file}>
        <a href={relative(out, file)} aria-current={file === out ? 'page' : undefined}>
          {pages.get(file)?.title}
        </a>
      </li>
    );
    const sections = (here ?? []).filter((h) => h.level === 2);
    return (
      <>
        {sections.length > 0 ? (
          <>
            <h2>{words.here}</h2>
            <ul>
              {sections.map((h) => (
                <li key={h.id}>
                  <a href={`#${h.id}`}>{h.text}</a>
                </li>
              ))}
            </ul>
          </>
        ) : null}
        <h2>{words.guide}</h2>
        <ul>{guideIds(language).map((id) => item(`${language}/${id}.html`))}</ul>
        <h2>{words.reference}</h2>
        <ul>{references.map((rel) => item(`reference/${rel}.html`))}</ul>
      </>
    );
  };

  const files = new Map<string, string>();
  for (const [out, page] of pages) {
    const found = GUIDE.exec(page.source.path);
    const language: Language = found?.[1] === 'fr' ? 'fr' : 'en';
    const twin = found ? `${language === 'en' ? 'fr' : 'en'}/${found[2]}.html` : undefined;
    const ids = guideIds(language);
    const at = found ? ids.indexOf(found[2]) : -1;
    const near = (step: number) => (at === -1 ? undefined : ids[at + step]);
    const previous = near(-1);
    const next = near(1);
    files.set(
      out,
      html(
        <Shell
          out={out}
          language={language}
          title={page.title}
          other={twin && pages.has(twin) ? relative(out, twin) : undefined}
          nav={navigation(out, language, page.headings)}
        >
          {found ? null : <p className="notice">{WORDS.en.notice}</p>}
          <div dangerouslySetInnerHTML={{ __html: page.body }} />
          {previous || next ? (
            <div className="around">
              {previous ? <a href={`${previous}.html`}>← {WORDS[language].previous}: {pages.get(`${language}/${previous}.html`)?.title}</a> : null}
              {next ? <a className="next" href={`${next}.html`}>{WORDS[language].next}: {pages.get(`${language}/${next}.html`)?.title} →</a> : null}
            </div>
          ) : null}
        </Shell>,
      ),
    );
  }

  // Each page's sentence is the one the guide's first page gives it: one source.
  for (const language of ['en', 'fr'] as const) {
    const words = WORDS[language];
    const first = sources.find((page) => page.path === `docs/guide/${language}/index.md`)?.text ?? '';
    const sentences = new Map<string, string>([['index', words.start]]);
    for (const [, id, sentence] of first.matchAll(/^- \[[^\]]+\]\(([a-z-]+)\.md\) — (.+)$/gm)) {
      const text = stripInlineMarkdown(sentence);
      sentences.set(id, glued(text.charAt(0).toUpperCase() + text.slice(1)));
    }
    const ids = guideIds(language);
    for (const id of ids) {
      if (!ENTRIES.some((entry) => entry.includes(id))) problems.push(`docs/guide/${language}/${id}.md: under no entry of the front page`);
      else if (!sentences.has(id)) problems.push(`docs/guide/${language}/index.md: no sentence for « ${id} »`);
    }
    const out = front(language);
    files.set(
      out,
      html(
        <Shell
          out={out}
          language={language}
          title={words.home}
          other={front(language === 'en' ? 'fr' : 'en')}
          nav={navigation(out, language)}
        >
          <h1>{words.home}</h1>
          <p className="lead">{glued(words.lead.join(' '))}</p>
          {figures['index-schema'] ? <Figure figure={figures['index-schema']} language={language} /> : null}
          <div className="entries">
            {ENTRIES.map((entry, i) => (
              <section key={words.entries[i]}>
                <h2>{words.entries[i]}</h2>
                <ul>
                  {entry
                    .filter((id) => ids.includes(id))
                    .map((id) => (
                      <li key={id}>
                        <a href={`${language}/${id}.html`}>{pages.get(`${language}/${id}.html`)?.title}</a>
                        <span>{sentences.get(id)}</span>
                      </li>
                    ))}
                </ul>
              </section>
            ))}
          </div>
        </Shell>,
      ),
    );
  }
  const images = new Set([...pages.values()].flatMap((page) => page.images));
  return { files, problems, repoLinks, images };
}
