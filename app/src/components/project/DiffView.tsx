import { useMemo } from 'react';
import type { DiffLine } from '../../lib/diff';
import { t } from '../../i18n';

/** How many unchanged lines stay on each side of a change; a longer stretch is folded into one row. */
const CONTEXT = 3;

type Row = { type: 'line'; line: DiffLine } | { type: 'folded'; count: number };

/** The lines to draw: every changed line and its context, the rest folded. */
function rows(lines: DiffLine[]): Row[] {
  const near = new Array<boolean>(lines.length).fill(false);
  lines.forEach((line, index) => {
    if (line.kind === 'same') return;
    for (let k = Math.max(0, index - CONTEXT); k <= Math.min(lines.length - 1, index + CONTEXT); k += 1) {
      near[k] = true;
    }
  });
  const out: Row[] = [];
  let folded = 0;
  lines.forEach((line, index) => {
    if (near[index]) {
      if (folded > 0) out.push({ type: 'folded', count: folded });
      folded = 0;
      out.push({ type: 'line', line });
    } else {
      folded += 1;
    }
  });
  if (folded > 0) out.push({ type: 'folded', count: folded });
  return out;
}

const SIGN: Record<DiffLine['kind'], string> = { same: ' ', added: '+', removed: '−' };

/**
 * A comparison of two texts, line by line. A change is a colour, a sign **and** a word for a screen reader,
 * never the colour alone; the text is drawn as text (GC19).
 */
export function DiffView({ lines, label }: { lines: DiffLine[]; label: string }) {
  const shown = useMemo(() => rows(lines), [lines]);
  const changed = lines.some((line) => line.kind !== 'same');
  if (!changed) {
    return (
      <p className="text-sm" style={{ color: 'var(--wz-text-muted)' }} data-diff="empty">
        {t('projects.diff.none')}
      </p>
    );
  }
  return (
    <div
      role="group"
      aria-label={label}
      data-diff="lines"
      className="min-w-0 overflow-hidden text-xs"
      style={{
        border: '1px solid var(--wz-border)',
        borderRadius: 'var(--wz-radius)',
        fontFamily: 'var(--wz-font-mono)',
      }}
    >
      {shown.map((row, index) =>
        row.type === 'folded' ? (
          <div
            key={`f${index}`}
            data-diff-folded={row.count}
            className="px-2 py-0.5"
            style={{ color: 'var(--wz-text-muted)', backgroundColor: 'var(--wz-surface-muted)' }}
          >
            {t('projects.diff.folded', { count: row.count })}
          </div>
        ) : (
          <div
            key={`l${index}`}
            data-diff-line={row.line.kind}
            className="flex gap-2 px-2 py-0.5"
            style={{
              backgroundColor:
                row.line.kind === 'added'
                  ? 'var(--wz-success-soft)'
                  : row.line.kind === 'removed'
                    ? 'var(--wz-danger-soft)'
                    : 'transparent',
              color:
                row.line.kind === 'added'
                  ? 'var(--wz-success)'
                  : row.line.kind === 'removed'
                    ? 'var(--wz-danger)'
                    : 'var(--wz-text)',
            }}
          >
            <span aria-hidden="true" className="shrink-0 select-none">
              {SIGN[row.line.kind]}
            </span>
            {row.line.kind !== 'same' ? (
              <span className="sr-only">{t(`projects.diff.${row.line.kind}`)}</span>
            ) : null}
            <span
              className="min-w-0 flex-1"
              style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}
            >
              {row.line.text === '' ? ' ' : row.line.text}
            </span>
          </div>
        ),
      )}
    </div>
  );
}
