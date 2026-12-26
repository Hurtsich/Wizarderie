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

/** A line of a page as an excerpt shows it: its words, without the marks that draw its block. */
interface Line {
  text: string;
  /** A sentence of a paragraph: what stands for a page when no line holds the words. */
  prose: boolean;
}

const FENCE = /^(`{3,}|~{3,})\s*(.*)$/;
// A table's separator or a rule: nothing to read.
const DRAWN_ONLY = /^(?=.*[-*_])[|\s:*_-]+$/;
// A quote, a heading, a bullet, a number or a task box, each followed by a space: `--lead` is none.
const BLOCK_MARK = /^(?:>\s*|(?:#{1,6}|[-*+]|\d+[.)]|\[[ xX]\])\s+)/;

function readLine(line: string): Line {
  if (line.startsWith('|')) {
    const cells = line
      .split(/(?<!\\)\|/)
      .map((cell) => stripInlineMarkdown(cell.replace(/\\\|/g, '|')))
      .filter(Boolean);
    return { text: cells.join(' · '), prose: false };
  }

  let rest = line;
  while (BLOCK_MARK.test(rest)) rest = rest.replace(BLOCK_MARK, '');
  const image = /^!\[([^\]]*)\]\([^)]*\)$/.exec(rest);
  if (image) return { text: image[1], prose: false };
  return { text: stripInlineMarkdown(rest), prose: rest === line };
}

function readLines(markdown: string): Line[] {
  const lines: Line[] = [];
  let fence: { mark: string; figure: boolean } | null = null;

  for (const line of markdown.split('\n').map((l) => l.trim())) {
    const found = FENCE.exec(line);
    if (fence) {
      if (found && found[1].startsWith(fence.mark) && !found[2]) fence = null;
      // Code keeps its characters; a figure's block only names the drawing.
      else if (!fence.figure) lines.push({ text: line, prose: false });
    } else if (found) {
      fence = { mark: found[1], figure: found[2] === 'figure' };
    } else if (!DRAWN_ONLY.test(line)) {
      lines.push(readLine(line));
    }
  }

  return lines.filter((line) => line.text);
}

function firstLine(lines: Line[], title: string): string {
  const body = lines.filter((line) => line.text !== title);
  return (body.find((line) => line.prose) ?? body[0])?.text ?? title;
}

function findExcerpt(page: DocPage, words: string[]): string {
  const lines = readLines(page.text);
  const holds = (line: Line) => {
    const n = normalize(line.text);
    return (word: string) => n.includes(word);
  };

  const found =
    lines.find((line) => words.every(holds(line))) ?? lines.find((line) => words.some(holds(line)));
  return found?.text ?? firstLine(lines, page.title);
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
      titleHits.push({
        page: page.id,
        title: page.title,
        excerpt: firstLine(readLines(page.text), page.title),
      });
      continue;
    }

    const normText = normalize(page.text);
    if (words.every((w) => normText.includes(w))) {
      textHits.push({
        page: page.id,
        title: page.title,
        excerpt: findExcerpt(page, words),
      });
    }
  }

  return [...titleHits, ...textHits].slice(0, MAX_HITS);
}
