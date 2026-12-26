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
// A heading is a block of one line, a bullet or a number starts one: inside a quote or not.
const HEADING = /^(?:>\s*)*#{1,6}\s/;
const ITEM = /^(?:>\s*)*(?:[-*+]|\d+[.)])\s/;
const IMAGE = /^!\[([^\]]*)\]\([^)]*\)$/;
// A code span closes on a run of backticks as long as the one that opened it.
const CODE_SPAN = /(?<!`)(`+)(?!`)[\s\S]*?(?<!`)\1(?!`)/g;
// Stands for an asterisk of code while the marks are taken out.
const CODE_STAR = '\uE000';

function stripMarks(text: string): string {
  const shielded = text.replace(CODE_SPAN, (code) => code.replaceAll('*', CODE_STAR));
  return stripInlineMarkdown(shielded).replaceAll(CODE_STAR, '*');
}

function readRow(line: string): Line {
  const cells = line
    .split(/(?<!\\)\|/)
    .map((cell) => stripMarks(cell.replace(/\\\|/g, '|')))
    .filter(Boolean);
  return { text: cells.join(' · '), prose: false };
}

/** The lines of one block, read together: a pair of marks may open on one and close on the next. */
function readBlock(block: Line[]): Line[] {
  const texts = stripMarks(block.map((line) => line.text).join('\n')).split('\n');
  return texts.map((text, i) => ({ text: text.trim(), prose: block[i].prose }));
}

function readLines(markdown: string): Line[] {
  const lines: Line[] = [];
  let fence: { mark: string; figure: boolean } | null = null;
  let block: Line[] = [];
  const endBlock = () => {
    if (block.length) lines.push(...readBlock(block));
    block = [];
  };

  let quoted = false;

  for (const line of markdown.split('\n').map((l) => l.trim())) {
    // A quote interrupts the paragraph before it.
    const opensQuote = !quoted && line.startsWith('>');
    quoted = line.startsWith('>');
    const found = FENCE.exec(line);
    if (fence) {
      if (found && found[1].startsWith(fence.mark) && !found[2]) fence = null;
      // Code keeps its characters; a figure's block only names the drawing.
      else if (!fence.figure) lines.push({ text: line, prose: false });
      continue;
    }

    let rest = line;
    while (BLOCK_MARK.test(rest)) rest = rest.replace(BLOCK_MARK, '');
    const image = IMAGE.exec(rest);

    if (found) {
      endBlock();
      fence = { mark: found[1], figure: found[2] === 'figure' };
    } else if (!rest || DRAWN_ONLY.test(line)) {
      endBlock();
    } else if (line.startsWith('|')) {
      endBlock();
      lines.push(readRow(line));
    } else if (image) {
      endBlock();
      lines.push({ text: image[1], prose: false });
    } else {
      if (opensQuote || HEADING.test(line) || ITEM.test(line)) endBlock();
      block.push({ text: rest, prose: rest === line });
      if (HEADING.test(line)) endBlock();
    }
  }
  endBlock();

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
