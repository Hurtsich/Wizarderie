import { t } from '../../i18n';
import { slug } from './slug';

export interface HeadingEntry {
  level: 2 | 3;
  id: string;
  text: string;
}

/** Extracts level-2 and level-3 headings from Markdown, skipping fenced code blocks, with deduplicated ids. */
export function extractHeadings(markdown: string): HeadingEntry[] {
  const entries: HeadingEntry[] = [];
  const seen = new Map<string, number>();
  let inFence = false;

  for (const rawLine of markdown.split('\n')) {
    const line = rawLine.trimEnd();
    if (/^(`{3,}|~{3,})/.test(line.trimStart())) {
      inFence = !inFence;
      continue;
    }
    if (inFence) continue;

    const match = /^(#{1,6})\s+(.+?)\s*$/.exec(line);
    if (!match) continue;
    const level = match[1].length;
    const text = match[2]
      .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
      .replace(/`([^`]+)`/g, '$1')
      .replace(/\*\*([^*]+)\*\*/g, '$1')
      .replace(/\*([^*]+)\*/g, '$1')
      .trim();

    const base = slug(text) || 'section';
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    const id = count === 0 ? base : `${base}-${count}`;

    if (level === 2 || level === 3) {
      entries.push({ level, id, text });
    }
  }

  return entries;
}

export function Contents({
  headings,
  onSelect,
}: {
  headings: HeadingEntry[];
  onSelect: (id: string) => void;
}) {
  if (headings.length === 0) return null;

  return (
    <nav aria-label={t('docs.contents')} className="text-xs">
      <h2
        className="mb-2 text-xs font-semibold uppercase tracking-wide"
        style={{ color: 'var(--wz-text-muted)' }}
      >
        {t('docs.contents')}
      </h2>
      <ul className="flex flex-col gap-1">
        {headings.map((item) => (
          <li key={item.id} className={item.level === 3 ? 'pl-3' : undefined}>
            <button
              type="button"
              onClick={() => onSelect(item.id)}
              className="cursor-pointer text-left hover:underline"
              style={{ color: 'var(--wz-text-muted)' }}
            >
              {item.text}
            </button>
          </li>
        ))}
      </ul>
    </nav>
  );
}
