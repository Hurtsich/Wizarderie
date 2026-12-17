import { describe, expect, it } from 'vitest';
import { diffLines } from './diff';

const kinds = (lines: ReturnType<typeof diffLines>) => lines.map((l) => l.kind);
const count = (lines: ReturnType<typeof diffLines>, kind: string) =>
  lines.filter((l) => l.kind === kind).length;

describe('diffLines', () => {
  it('t01_two_equal_texts_are_all_same', () => {
    const out = diffLines('a\nb\nc', 'a\nb\nc');
    expect(out).toEqual([
      { kind: 'same', text: 'a' },
      { kind: 'same', text: 'b' },
      { kind: 'same', text: 'c' },
    ]);
  });

  it('t01_a_line_added_a_line_removed_a_line_changed', () => {
    expect(diffLines('a\nc', 'a\nb\nc')).toEqual([
      { kind: 'same', text: 'a' },
      { kind: 'added', text: 'b' },
      { kind: 'same', text: 'c' },
    ]);
    expect(diffLines('a\nb\nc', 'a\nc')).toEqual([
      { kind: 'same', text: 'a' },
      { kind: 'removed', text: 'b' },
      { kind: 'same', text: 'c' },
    ]);
    expect(diffLines('a\nb\nc', 'a\nB\nc')).toEqual([
      { kind: 'same', text: 'a' },
      { kind: 'removed', text: 'b' },
      { kind: 'added', text: 'B' },
      { kind: 'same', text: 'c' },
    ]);
  });

  it('t01_a_first_version_against_nothing_is_all_added', () => {
    const out = diffLines('', 'one\ntwo');
    expect(kinds(out)).toEqual(['added', 'added']);
    expect(diffLines('one', '')).toEqual([{ kind: 'removed', text: 'one' }]);
    expect(diffLines('', '')).toEqual([]);
  });

  it('t01_the_longest_common_subsequence_keeps_what_is_moved_around', () => {
    // Nothing shared at the head or the tail: the subsequence `b`, `c` is what stays.
    const out = diffLines('x\nb\ny\nc', 'b\nz\nc\nw');
    expect(out.filter((l) => l.kind === 'same').map((l) => l.text)).toEqual(['b', 'c']);
    expect(count(out, 'removed')).toBe(2);
    expect(count(out, 'added')).toBe(2);
  });

  it('t01_a_repeated_line_at_the_edges_is_not_counted_twice', () => {
    expect(diffLines('x', 'x\nx')).toEqual([
      { kind: 'same', text: 'x' },
      { kind: 'added', text: 'x' },
    ]);
    expect(diffLines('x\nx', 'x')).toEqual([
      { kind: 'same', text: 'x' },
      { kind: 'removed', text: 'x' },
    ]);
  });

  it('t01_three_thousand_lines_with_one_changed_in_the_middle', () => {
    const lines = Array.from({ length: 3000 }, (_, i) => `line ${i}`);
    const changed = [...lines];
    changed[1500] = 'line 1500, changed';
    const out = diffLines(lines.join('\n'), changed.join('\n'));
    expect(out).toHaveLength(3001);
    expect(count(out, 'removed')).toBe(1);
    expect(count(out, 'added')).toBe(1);
    expect(out[1500]).toEqual({ kind: 'removed', text: 'line 1500' });
    expect(out[1501]).toEqual({ kind: 'added', text: 'line 1500, changed' });
  });

  it('t01_a_changed_middle_too_large_to_compare_is_all_removed_then_all_added', () => {
    const before = Array.from({ length: 5000 }, (_, i) => `a${i}`).join('\n');
    const after = Array.from({ length: 5000 }, (_, i) => `b${i}`).join('\n');
    const out = diffLines(before, after);
    expect(count(out, 'removed')).toBe(5000);
    expect(count(out, 'added')).toBe(5000);
    expect(kinds(out).indexOf('added')).toBe(5000);
  });
});
