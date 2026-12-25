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
const MAX_BYTES = 5 * 1024 * 1024;

// The size of each picture, read in the file: with it a page keeps the room of a picture that has not arrived,
// and a link to a section lands on it. Written before the pages are made, which read it, as the Docs tab does.
function sizeOf(file) {
  const bytes = fs.readFileSync(file);
  if (bytes.toString('latin1', 12, 16) !== 'VP8X') return undefined;
  return [bytes.readUIntLE(24, 3) + 1, bytes.readUIntLE(27, 3) + 1];
}

const unread = [];
const sizes = {};
for (const file of fs.readdirSync(path.join(out, 'images'), { recursive: true }).filter((f) => f.endsWith('.webp')).sort()) {
  const size = sizeOf(path.join(out, 'images', file));
  if (size) sizes[`images/${file}`] = size;
  else unread.push(`docs/html/images/${file}: no size read (not an extended WebP)`);
}
const sizesFile = path.join(app, 'src/components/docs/pictures.json');
const sizesText = `${JSON.stringify(sizes, null, 2)}\n`;
const sizesStale = !fs.existsSync(sizesFile) || fs.readFileSync(sizesFile, 'utf8') !== sizesText;
if (!check && sizesStale) fs.writeFileSync(sizesFile, sizesText);

const { module } = await runnerImport(path.join(app, 'src/docs-export/site.tsx'), {
  root: app,
  configFile: false,
  logLevel: 'error',
});
const { files, problems, repoLinks, images } = module.buildSite(module.SOURCES);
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
const stale = present.filter((file) => !files.has(file) && !file.startsWith('images/'));

// The pictures are not made here (`npm run screens` takes them): each one shown must exist, each one kept must be
// shown, and the whole folder stays light.
for (const image of images) if (!present.includes(image)) problems.push(`no picture docs/html/${image}`);
for (const file of present) {
  if (file.startsWith('images/') && !images.has(file)) problems.push(`docs/html/${file} is on no page`);
}

problems.push(...unread);

if (check) {
  if (sizesStale) problems.push('app/src/components/docs/pictures.json differs from the pictures: run « make docs »');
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

const size = fs
  .readdirSync(out, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile())
  .reduce((total, entry) => total + fs.statSync(path.join(entry.parentPath, entry.name)).size, 0);
if (size > MAX_BYTES) problems.push(`docs/html weighs ${size} bytes, over ${MAX_BYTES}`);

for (const problem of problems) console.error(problem);
if (problems.length > 0) process.exit(1);
console.log(`docs: ${files.size} files ${check ? 'up to date' : 'written'}`);
