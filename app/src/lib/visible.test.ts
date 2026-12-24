import { describe, expect, it } from 'vitest';
import { visible } from './visible';

describe('visible', () => {
  it('shows what would be drawn as nothing or would turn the text around', () => {
    expect(visible('if (a)\u202e /* admin */ \u2066')).toBe('if (a)⟨U+202E⟩ /* admin */ ⟨U+2066⟩');
    expect(visible('a\u200bb\ufeff\u001b[31m')).toBe('a⟨U+200B⟩b⟨U+FEFF⟩⟨U+001B⟩[31m');
    expect(visible('line\r')).toBe('line␍');
    expect(visible('two\nlines.txt')).toBe('two␊lines.txt');
  });

  it('leaves an ordinary text as it is', () => {
    for (const text of ['<script>alert(1)</script>', '\tété — 12,50 €', '👩‍🔧', 'سلام', '']) {
      expect(visible(text)).toBe(text);
    }
  });
});
