/** One line of a comparison: shared by both texts, only in the new one, or only in the old one. */
export type DiffLine = { kind: 'same' | 'added' | 'removed'; text: string };

/**
 * Past this many cells the table of the longest common subsequence is not built (about 64 MB): the lines left
 * between the shared head and tail are then all shown as removed, then all as added. A text of `MAX_SPEC`
 * characters is a few thousand lines, whose changed middle is far below it.
 */
const MAX_CELLS = 16_000_000;

/** A text as lines: no text is no line, and a text that ends with a newline has no empty last line. */
function linesOf(text: string): string[] {
  if (text === '') return [];
  const lines = text.split('\n');
  if (lines[lines.length - 1] === '') lines.pop();
  return lines;
}

/**
 * What changed from `before` to `after`, line by line, in reading order; a changed line is a removed one then an
 * added one. The lines the two texts share at their head and at their tail are dropped from the search, then the
 * longest common subsequence of what is left decides which lines are `same`.
 */
export function diffLines(before: string, after: string): DiffLine[] {
  const a = linesOf(before);
  const b = linesOf(after);

  let head = 0;
  while (head < a.length && head < b.length && a[head] === b[head]) head += 1;
  let tail = 0;
  while (
    tail < a.length - head &&
    tail < b.length - head &&
    a[a.length - 1 - tail] === b[b.length - 1 - tail]
  ) {
    tail += 1;
  }

  const out: DiffLine[] = [];
  for (let i = 0; i < head; i += 1) out.push({ kind: 'same', text: a[i] });

  const mid = a.slice(head, a.length - tail);
  const rest = b.slice(head, b.length - tail);
  const n = mid.length;
  const m = rest.length;

  if (n === 0 || m === 0 || (n + 1) * (m + 1) > MAX_CELLS) {
    for (const text of mid) out.push({ kind: 'removed', text });
    for (const text of rest) out.push({ kind: 'added', text });
  } else {
    // lcs[i * width + j]: the length of the longest common subsequence of mid[i..] and rest[j..].
    const width = m + 1;
    const lcs = new Uint32Array((n + 1) * width);
    for (let i = n - 1; i >= 0; i -= 1) {
      for (let j = m - 1; j >= 0; j -= 1) {
        lcs[i * width + j] =
          mid[i] === rest[j]
            ? lcs[(i + 1) * width + j + 1] + 1
            : Math.max(lcs[(i + 1) * width + j], lcs[i * width + j + 1]);
      }
    }
    let i = 0;
    let j = 0;
    while (i < n && j < m) {
      if (mid[i] === rest[j]) {
        out.push({ kind: 'same', text: mid[i] });
        i += 1;
        j += 1;
      } else if (lcs[(i + 1) * width + j] >= lcs[i * width + j + 1]) {
        out.push({ kind: 'removed', text: mid[i] });
        i += 1;
      } else {
        out.push({ kind: 'added', text: rest[j] });
        j += 1;
      }
    }
    for (; i < n; i += 1) out.push({ kind: 'removed', text: mid[i] });
    for (; j < m; j += 1) out.push({ kind: 'added', text: rest[j] });
  }

  for (let k = a.length - tail; k < a.length; k += 1) out.push({ kind: 'same', text: a[k] });
  return out;
}
