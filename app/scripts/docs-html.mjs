// Writes docs/html from the Markdown of docs/ (`make docs`). With `--check`, writes nothing and exits 1 when
// the committed pages differ, a page of the guide lacks its schema or its graph, or a link is dead.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { runnerImport } from 'vite';

const app = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const root = path.resolve(app, '..');
const out = path.join(root, 'docs/html');
const check = process.argv.includes('--check');

const { module } = await runnerImport(path.join(app, 'src/docs-export/site.tsx'), {
  root: app,
  configFile: false,
  logLevel: 'error',
});
const { files, problems, repoLinks } = module.buildSite(module.SOURCES);
const read = (file) => fs.readFileSync(path.join(app, 'src', file), 'utf8');
files.set(
  'style.css',
  module.styleSheet({
    tokens: read('styles/tokens.css'),
    site: read('docs-export/site.css'),
    figures: read('components/docs/figures/figures.css'),
  }),
);
for (const [page, target] of repoLinks) {
  if (!fs.existsSync(path.join(root, target))) problems.push(`${page}: no file « ${target} »`);
}

const present = fs.existsSync(out)
  ? fs.readdirSync(out, { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile())
      .map((entry) => path.relative(out, path.join(entry.parentPath, entry.name)))
  : [];
const stale = present.filter((file) => !files.has(file));

if (check) {
  const differs = [...files].filter(([file, text]) => {
    const at = path.join(out, file);
    return !fs.existsSync(at) || fs.readFileSync(at, 'utf8') !== text;
  });
  for (const [file] of differs) problems.push(`docs/html/${file} differs from its source: run « make docs »`);
  for (const file of stale) problems.push(`docs/html/${file} has no source any more: run « make docs »`);
} else {
  for (const file of stale) fs.rmSync(path.join(out, file));
  for (const [file, text] of files) {
    fs.mkdirSync(path.dirname(path.join(out, file)), { recursive: true });
    fs.writeFileSync(path.join(out, file), text);
  }
}

for (const problem of problems) console.error(problem);
if (problems.length > 0) process.exit(1);
console.log(`docs: ${files.size} files ${check ? 'up to date' : 'written'}`);
