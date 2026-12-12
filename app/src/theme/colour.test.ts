import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { contrast, mix, palette } from './colour';

const TOKENS = fs.readFileSync(path.resolve(import.meta.dirname, '../styles/tokens.css'), 'utf8');

describe('colour', () => {
  it('t07_mix_and_contrast_hold_their_ends', () => {
    expect(mix('#102030', '#f0e0d0', 0)).toBe('#102030');
    expect(mix('#102030', '#f0e0d0', 1)).toBe('#f0e0d0');
    const half = mix('#000000', '#ffffff', 0.5);
    expect(half).not.toBe('#808080'); // OKLab's middle grey is lighter than sRGB's
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 5);
    expect(contrast('#777777', '#777777')).toBeCloseTo(1, 5);
  });

  it('t07_palette_reads_the_two_blocks_of_tokens_css', () => {
    const light = palette(TOKENS, 'light');
    const dark = palette(TOKENS, 'dark');
    expect(Object.keys(dark).sort()).toEqual(Object.keys(light).sort());
    expect(light.bg).toBe('#f6f7f9');
    expect(dark.bg).toBe('#111317');
  });

  it('t07_the_system_dark_block_holds_the_dark_values', () => {
    // The block a root with no `data-theme` falls back on is a copy: it may not drift from the dark block.
    const at = TOKENS.indexOf(':root:not([data-theme])');
    expect(at).toBeGreaterThan(0);
    const copy = TOKENS.slice(at).replace(':root:not([data-theme])', ":root[data-theme='dark']");
    expect(palette(copy, 'dark')).toEqual(palette(TOKENS, 'dark'));
  });
});
