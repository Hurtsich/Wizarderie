import { describe, expect, it } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';
import { MOVING } from '../theme/cycle';

const SRC = path.resolve(import.meta.dirname, '..');
const TOKENS = fs.readFileSync(path.resolve(import.meta.dirname, 'tokens.css'), 'utf8');

/** A colour written as a literal: `#rgb`, `#rrggbb` (and their alpha forms), `rgb(`, `rgba(`, `hsl(`, `hsla(`, `oklch(`. */
export const COLOUR_LITERAL = /#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})(?![\w-])|\b(?:rgba?|hsla?|oklch)\(/;

function sources(entry: string): string[] {
  const full = path.join(SRC, entry);
  if (fs.statSync(full).isFile()) return [full];
  return fs.readdirSync(full, { withFileTypes: true }).flatMap((child) => {
    const rel = path.join(entry, child.name);
    if (child.isDirectory()) return sources(rel);
    // A test may state the colour it asserts; the page's own files may not hold one.
    return /\.(tsx?|css)$/.test(child.name) && !/\.test\./.test(child.name) ? [path.join(SRC, rel)] : [];
  });
}

describe('where a colour is written', () => {
  it('t03_no_component_page_or_header_holds_a_colour_literal', () => {
    const files = [...sources('components'), ...sources('pages'), ...sources('App.tsx')];
    expect(files.length).toBeGreaterThan(20);
    const found: string[] = [];
    for (const file of files) {
      fs.readFileSync(file, 'utf8')
        .split('\n')
        .forEach((line, index) => {
          if (COLOUR_LITERAL.test(line)) found.push(`${path.relative(SRC, file)}:${index + 1}: ${line.trim()}`);
        });
    }
    expect(found, 'a colour is a variable of tokens.css').toEqual([]);
  });

  it('t03_the_detector_sees_each_form_of_literal', () => {
    for (const literal of ['#111', '#111317', '#11131780', 'rgb(1 2 3)', 'rgba(0,0,0,.5)', 'hsl(0 0% 0%)', 'oklch(0.5 0 0)']) {
      expect(COLOUR_LITERAL.test(`color: ${literal};`), literal).toBe(true);
    }
    for (const fine of ['var(--wz-text)', 'href="#main"', 'text-state-doing', 'id="section-3"']) {
      expect(COLOUR_LITERAL.test(fine), fine).toBe(false);
    }
  });

  it('t04_the_terminal_tokens_are_in_both_blocks_with_the_same_values_and_never_move', () => {
    const block = (selector: string) => {
      const start = TOKENS.indexOf(`\n${selector} {`);
      expect(start, selector).toBeGreaterThan(-1);
      return TOKENS.slice(start, TOKENS.indexOf('\n}', start));
    };
    const light = block(':root');
    const dark = block(":root[data-theme='dark']");
    for (const name of ['terminal-bg', 'terminal-text', 'terminal-cursor']) {
      const value = (css: string) => new RegExp(`--wz-${name}:\\s*(#[0-9a-fA-F]{6});`).exec(css)?.[1];
      expect(value(light), `${name} in the light block`).toBeDefined();
      expect(value(dark), `${name} in the dark block`).toBe(value(light));
      expect((MOVING as readonly string[]).includes(name), `${name} in MOVING`).toBe(false);
    }
  });
});
