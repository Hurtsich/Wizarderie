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

// Each call renders the whole guide: more than five seconds on a loaded machine.
describe('docs/html', { timeout: 60_000 }, () => {
  it('finds nothing wrong in the pages of the repository', () => {
    expect(buildSite(SOURCES).problems).toEqual([]);
  });

  it('fails on a page of the guide without its schema, or without its graph', () => {
    const without = (id: string) => buildSite(changed('docs/guide/fr/configuration.md', `\`\`\`figure\n${id}\n\`\`\``, '')).problems;
    expect(without('config-schema')).toContain('docs/guide/fr/configuration.md: no schema');
    expect(without('config-graph')).toContain('docs/guide/fr/configuration.md: no graph');
  });

  it('fails on an unknown figure, a figure no page shows and a dead anchor', () => {
    const unknown = buildSite(changed('docs/guide/en/runs.md', 'runs-graph\n', 'no-such\n'));
    expect(unknown.problems).toContain('docs/guide/en/runs.md: unknown figure « no-such »');
    const unused = buildSite(SOURCES, { ...FIGURES, orphan: FIGURES['runs-graph'] });
    expect(unused.problems).toEqual(['figure « orphan » is on no page']);
    const dead = buildSite(changed('docs/guide/en/runs.md', '#why-a-card-starts-or-does-not', '#gone'));
    expect(dead.problems).toEqual(['en/runs.html: no anchor « gone » in reference/workflow.html']);
  });

  it('opens on a front page of its language, and fails on a page with no sentence there', () => {
    const { files } = buildSite(SOURCES);
    expect(files.get('index.fr.html')).toContain('<html lang="fr">');
    expect(files.get('index.fr.html')).toContain('Je découvre');
    expect(files.get('index.fr.html')).not.toContain('I am discovering it');
    expect(files.get('fr/runs.html')).toContain('href="../index.fr.html"');
    const without = buildSite(changed('docs/guide/en/index.md', '[Harnesses](harnesses.md) —', '[Harnesses](harnesses.md):'));
    expect(without.problems).toEqual(['docs/guide/en/index.md: no sentence for « harnesses »']);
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

  it('keeps the room of each picture, so that a link to a section lands on it', () => {
    const { files } = buildSite(SOURCES);
    const pictures = [...files.values()].flatMap((text) => text.match(/<img [^>]*>/g) ?? []);
    expect(pictures.length).toBeGreaterThan(0);
    for (const picture of pictures) expect(picture).toMatch(/ width="\d+" height="\d+"/);
  });

  it('never breaks a line just inside French quotes, and leaves code as written', () => {
    const { files } = buildSite(changed('docs/guide/fr/configuration.md', '\n## ', '\n`echo « a »`\n\n## '));
    expect(files.get('fr/configuration.html')).toContain('<code>echo « a »</code>');
    for (const [name, text] of files) {
      if (!/^(index\.fr|fr\/)/.test(name)) continue;
      expect(text.replace(/<(pre|code)[\s>][\s\S]*?<\/\1>/g, ''), name).not.toMatch(/«[ \n]|[ \n]»/);
    }
  });

  it('gives a figure words for who does not see its arrows', () => {
    const page = buildSite(SOURCES).files.get('fr/concepts.html') ?? '';
    expect(page).toContain('En relecture → En cours: corrections');
  });
});
