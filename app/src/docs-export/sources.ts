/** A Markdown page of the repository that docs/html is made from. */
export interface SourcePage {
  /** Its path from the root of the repository. */
  path: string;
  text: string;
}

const modules = import.meta.glob(
  ['../../../docs/guide/*/*.md', '../../../docs/*.md', '../../../docs/harnesses/*.md'],
  { query: '?raw', import: 'default', eager: true },
) as Record<string, string>;

/** The guide's two languages and the reference; the decisions are linked to as files. */
export const SOURCES: SourcePage[] = Object.entries(modules)
  .map(([key, text]) => ({ path: key.replace('../../../', ''), text }))
  .sort((a, b) => (a.path < b.path ? -1 : 1));
