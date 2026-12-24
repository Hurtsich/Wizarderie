import { stripInlineMarkdown, type DocPage } from './pages';

export interface Hit {
  page: string;
  title: string;
  excerpt: string;
}

const MAX_HITS = 20;

function normalize(text: string): string {
  return text
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase();
}

function findExcerpt(page: DocPage, words: string[]): string {
  const lines = page.text
    .split('\n')
    .map((line) => line.trim())
    .filter(Boolean);

  const allInLine = lines.find((line) => {
    const n = normalize(line);
    return words.every((w) => n.includes(w));
  });
  if (allInLine) return allInLine;

  const anyInLine = lines.find((line) => {
    const n = normalize(line);
    return words.some((w) => n.includes(w));
  });
  if (anyInLine) return anyInLine;

  return lines[0] ?? page.title;
}

export function search(pages: DocPage[], query: string): Hit[] {
  const trimmed = query.trim();
  if (trimmed.length < 2) return [];

  const words = normalize(trimmed).split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];

  const titleHits: Hit[] = [];
  const textHits: Hit[] = [];

  for (const page of pages) {
    const normTitle = normalize(page.title);
    if (words.every((w) => normTitle.includes(w))) {
      const firstBodyLine = page.text
        .split('\n')
        .map((line) => line.trim())
        .find((line) => line.length > 0 && !line.startsWith('# '));
      titleHits.push({
        page: page.id,
        title: page.title,
        excerpt: stripInlineMarkdown(firstBodyLine ?? page.title),
      });
      continue;
    }

    const normText = normalize(page.text);
    if (words.every((w) => normText.includes(w))) {
      textHits.push({
        page: page.id,
        title: page.title,
        excerpt: stripInlineMarkdown(findExcerpt(page, words)),
      });
    }
  }

  return [...titleHits, ...textHits].slice(0, MAX_HITS);
}
