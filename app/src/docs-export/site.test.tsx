// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { buildSite, FIGURES, SOURCES } from './site';

/** The real sources, with `from` replaced by `to` in one file. */
function changed(path: string, from: string, to: string) {
  return SOURCES.map((page) => {
    if (page.path !== path) return page;
    expect(page.text).toContain(from);
    return { ...page, text: page.text.replace(from, to) };
  });
}

describe('docs/html', () => {
  it('finds nothing wrong in the pages of the repository', () => {
    expect(buildSite(SOURCES).problems).toEqual([]);
  });

  it('fails on a page of the guide without its schema, or without its graph', () => {
    const without = (id: string) => buildSite(changed('docs/guide/fr/runs.md', `\`\`\`figure\n${id}\n\`\`\``, '')).problems;
    expect(without('runs-schema')).toContain('docs/guide/fr/runs.md: no schema');
    expect(without('runs-graph')).toContain('docs/guide/fr/runs.md: no graph');
  });

  it('fails on an unknown figure, a figure no page shows and a dead anchor', () => {
    const unknown = buildSite(changed('docs/guide/en/runs.md', 'runs-graph\n', 'no-such\n'));
    expect(unknown.problems).toContain('docs/guide/en/runs.md: unknown figure « no-such »');
    const unused = buildSite(SOURCES, { ...FIGURES, orphan: FIGURES['runs-graph'] });
    expect(unused.problems).toEqual(['figure « orphan » is on no page']);
    const dead = buildSite(changed('docs/guide/en/runs.md', '#why-a-card-starts-or-does-not', '#gone'));
    expect(dead.problems).toEqual(['en/runs.html: no anchor « gone » in reference/workflow.html']);
  });

  it('writes pages that need no script and nothing from a network', () => {
    const { files } = buildSite(SOURCES);
    for (const [name, text] of files) {
      expect(text, name).not.toMatch(/<script|<link[^>]+href="https?:|src="https?:|url\(https?:|@import/);
    }
  });

  it('names the column of each cell of a wide table, for a phone', () => {
    const page = buildSite(SOURCES).files.get('en/harnesses.html') ?? '';
    expect(page).toContain('<table class="stack">');
    expect(page).toContain('<td data-th="hermes">');
  });

  it('gives a figure words for who does not see its arrows', () => {
    const page = buildSite(SOURCES).files.get('fr/concepts.html') ?? '';
    expect(page).toContain('review → in_progress: changes');
  });
});
