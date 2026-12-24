import { useMemo, useState } from 'react';
import type { LineHunk } from '../../api/types';
import { t } from '../../i18n';
import { visible } from '../../lib/visible';

/** How many lines are drawn at once: a long file is read by parts, and the page stays light. */
export const SLICE = 300;

type Row =
  | { kind: 'hunk'; text: string }
  | { kind: 'added' | 'removed' | 'same'; number: number; text: string }
  | { kind: 'note'; text: string };

/** The rows of the hunks, each line with its number: the new file's, or the old one's for a line removed. */
export function rowsOf(hunks: LineHunk[]): Row[] {
  const rows: Row[] = [];
  for (const hunk of hunks) {
    let [before, after] = [hunk.old_start, hunk.new_start];
    // What is left out before these lines; nothing is when they are the file's first.
    if (after > 1 || before > 1) rows.push({ kind: 'hunk', text: `⋯ ${visible(hunk.heading)}` });
    for (const line of hunk.lines) {
      const text = line.slice(1);
      if (line.startsWith('+')) rows.push({ kind: 'added', number: after++, text });
      else if (line.startsWith('-')) rows.push({ kind: 'removed', number: before++, text });
      else if (line.startsWith('\\')) rows.push({ kind: 'note', text: t('changes.noNewline') });
      else {
        rows.push({ kind: 'same', number: after++, text });
        before += 1;
      }
    }
  }
  return rows;
}

const SIGN = { added: '+', removed: '−', same: ' ' };
const COLOUR = {
  added: { backgroundColor: 'var(--wz-success-soft)', color: 'var(--wz-success)' },
  removed: { backgroundColor: 'var(--wz-danger-soft)', color: 'var(--wz-danger)' },
  same: { color: 'var(--wz-text)' },
};
const MUTED = { color: 'var(--wz-text-muted)', backgroundColor: 'var(--wz-surface-muted)' };

function Line({ row }: { row: Row }) {
  if (row.kind === 'hunk' || row.kind === 'note') {
    return (
      <div className="px-2 py-0.5" style={{ ...MUTED, overflowWrap: 'anywhere' }}>
        {row.text}
      </div>
    );
  }
  return (
    <div data-line={row.kind} className="flex gap-2 px-2" style={COLOUR[row.kind]}>
      <span aria-hidden="true" className="w-10 shrink-0 select-none text-right">
        {row.number}
      </span>
      <span aria-hidden="true" className="shrink-0 select-none" style={{ whiteSpace: 'pre' }}>
        {SIGN[row.kind]}
      </span>
      {row.kind === 'same' ? null : <span className="sr-only">{t(`changes.line.${row.kind}`)}</span>}
      <span className="min-w-0 flex-1" style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
        {visible(row.text) || ' '}
      </span>
    </div>
  );
}

/** The changed lines of one file, drawn as text a slice at a time. A change is a colour, a sign and a word. */
export function FileLines({ hunks }: { hunks: LineHunk[] }) {
  const rows = useMemo(() => rowsOf(hunks), [hunks]);
  const [shown, setShown] = useState(SLICE);
  const left = rows.length - shown;
  return (
    <div className="font-mono text-xs">
      {rows.slice(0, shown).map((row, index) => (
        <Line key={index} row={row} />
      ))}
      {left > 0 ? (
        <button
          type="button"
          onClick={() => setShown((count) => count + SLICE)}
          className="w-full cursor-pointer px-2 py-1.5 text-left font-sans underline"
          style={{ ...MUTED, color: 'var(--wz-accent)' }}
        >
          {t('changes.moreLines', { count: Math.min(SLICE, left), left })}
        </button>
      ) : null}
    </div>
  );
}
