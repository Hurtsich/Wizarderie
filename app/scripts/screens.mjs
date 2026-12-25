// Takes the guide's pictures of the application (`npm run screens`, after `make build`): a demo project, in
// English and in French, on a throwaway board, written to docs/html/images. Nothing else writes them, and
// no check plays this: a picture changes when somebody takes it again, and looks at it before committing it.
/* global Buffer, document, Image, setTimeout, window */
import { chromium } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const target = path.resolve(repoRoot, process.env.CARGO_TARGET_DIR ?? 'target');
const bin = path.join(target, 'release', 'wzdr');
// A fixed, neutral place: the pages of the application show paths, and the pictures are published.
const root = '/tmp/demo';

const TEXT = {
  en: {
    locale: 'en-US',
    description: 'A small online shop: the demonstration project of the guide.',
    spec: '# Shop\n\nA small online shop.\n\n## Pages\n\n- A catalogue.\n- A basket.\n',
    merged: 'Add the list of products',
    approved: 'Show the price with its currency',
    running: 'Write the basket page',
    later: ['Add a search box', 'Translate the order e-mail'],
    gesture: ['Create the payment account', 'By hand, on the provider’s site.'],
    question: 'Which currency do we show first?',
    options: ['Euro', 'US dollar'],
    note: 'Think about a dark logo',
    comment: '@user the price list is ready to look at.',
    guide: '# Price list\n\nThe prices of the demonstration shop.\n',
    what: 'The price list',
  },
  fr: {
    locale: 'fr-FR',
    description: 'Une petite boutique en ligne : le projet de démonstration du guide.',
    spec: '# Boutique\n\nUne petite boutique en ligne.\n\n## Pages\n\n- Un catalogue.\n- Un panier.\n',
    merged: 'Ajouter la liste des produits',
    approved: 'Afficher le prix avec sa devise',
    running: 'Écrire la page du panier',
    later: ['Ajouter un champ de recherche', 'Traduire le courriel de commande'],
    gesture: ['Créer le compte de paiement', 'À la main, sur le site du prestataire.'],
    question: 'Quelle devise montrer en premier ?',
    options: ['Euro', 'Dollar américain'],
    note: 'Penser à un logo sombre',
    comment: '@user la liste des prix est prête à être regardée.',
    guide: '# Liste des prix\n\nLes prix de la boutique de démonstration.\n',
    what: 'La liste des prix',
  },
};

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function until(what, ready) {
  const deadline = Date.now() + 60_000;
  while (!ready()) {
    if (Date.now() > deadline) throw new Error(`timed out: ${what}`);
    await sleep(200);
  }
}

async function demo(language, browser) {
  const text = TEXT[language];
  const [home, repo, user] = ['home', 'shop', 'user'].map((name) => path.join(root, name));
  for (const folder of [home, repo, user]) fs.mkdirSync(folder, { recursive: true });
  const env = { PATH: '/usr/local/bin:/usr/bin:/bin', HOME: user, LANG: 'C.UTF-8', WZDR_HOME: home, WZDR_FAKE_HARNESS: '1' };
  const run = (program, args) => execFileSync(program, args, { cwd: repo, env, encoding: 'utf8' });
  const wzdr = (...args) => run(bin, args);
  const json = (...args) => JSON.parse(wzdr('--json', ...args));

  run('git', ['init', '-q', '-b', 'main']);
  run('git', ['config', 'user.name', 'Demo']);
  run('git', ['config', 'user.email', 'demo@wzdr.invalid']);
  fs.writeFileSync(path.join(repo, 'README.md'), '# Shop\n');
  run('git', ['add', 'README.md']);
  run('git', ['commit', '-qm', 'start']);

  // The lead's harness too is the demonstration one: the front page shows a finished installation.
  fs.writeFileSync(path.join(home, 'config.toml'), 'config_version = 2\n\n[lead]\nharness = "fake"\n');
  const server = spawn(bin, ['serve', '--port', '0'], { cwd: repo, env, stdio: 'ignore' });
  try {
    const info = path.join(home, 'server.json');
    await until('the server', () => fs.existsSync(info) && JSON.parse(fs.readFileSync(info, 'utf8')).pid === server.pid);
    const address = `http://127.0.0.1:${JSON.parse(fs.readFileSync(info, 'utf8')).port}`;
    wzdr('init', '--name', 'shop', '--verify', 'true');
    for (const role of ['worker', 'researcher', 'qc']) wzdr('role', 'set', role, '--harness', 'fake');
    wzdr('setting', 'set', 'ui.language', language);
    wzdr('project', 'set', 'shop', '--description', text.description);
    fs.writeFileSync(path.join(root, 'spec.md'), text.spec);
    wzdr('project', 'spec', 'shop', '--set', path.join(root, 'spec.md'), '--base', '0', '-m', 'v1');

    const card = (title, script, ...more) =>
      json('card', 'create', title, '-d', `${title}.\n\nfake:\n${script}\n`, '--assignee', 'worker', ...more).id;
    const show = (id) => json('card', 'show', String(id));
    const reviewed = (file) => `commit ${file} ${file}\nmove review\nreview approve ok`;

    const merged = card(text.merged, reviewed('products.txt'), '--reviewer', 'qc', '--status', 'todo');
    await until('a first approval', () => show(merged).review_state === 'approved');
    wzdr('card', 'move', String(merged), 'done');
    await until('a merge', () => show(merged).merged_sha !== null);
    const projects = path.join(home, 'projects/shop/work');
    const work = path.join(projects, fs.readdirSync(projects).find((name) => name.startsWith(`${merged}-`)));
    fs.writeFileSync(path.join(work, 'prices.md'), text.guide);
    wzdr('deliver', String(merged), path.join(work, 'prices.md'), '--element', 'docs/prices', '--what', text.what);

    const approved = card(text.approved, reviewed('price.txt'), '--reviewer', 'qc', '--status', 'todo', '--priority', 'high');
    await until('a second approval', () => show(approved).review_state === 'approved');
    wzdr('card', 'comment', String(approved), text.comment);
    const running = card(text.running, 'says ...\nsleep 900000', '--status', 'todo');
    await until('a run at work', () => json('runs', '--active').length > 0);
    const [first] = text.later.map((title) => card(title, 'comment ok'));
    wzdr('gesture', String(first), text.gesture[0], '-d', text.gesture[1]);
    wzdr('request', 'ask', String(first), text.question, '--kind', 'decision', ...text.options.flatMap((o) => ['--option', o]), '--recommend', '1');
    wzdr('note', 'add', text.note);
    const request = json('request', 'list', '--open')[0].id;

    // The script the demonstration agents played is not part of a card: it goes once they have read it.
    for (const { id } of [merged, approved, running].map((n) => ({ id: n }))) wzdr('card', 'edit', String(id), '-d', `${show(id).title}.`);

    const token = fs.readFileSync(path.join(home, 'token'), 'utf8').trim();
    const context = await browser.newContext({ locale: text.locale, viewport: { width: 1100, height: 760 }, colorScheme: 'light' });
    await context.addInitScript(() => window.localStorage.setItem('wzdr.theme', 'light'));
    const page = await context.newPage();
    const out = path.join(repoRoot, 'docs/html/images', language);
    fs.mkdirSync(out, { recursive: true });
    const take = async (name, shown = page) => {
      await shown.evaluate(() => document.fonts.ready);
      await sleep(600);
      const png = (await shown.screenshot({ animations: 'disabled' })).toString('base64');
      const webp = await page.evaluate(async (data) => {
        const image = new Image();
        image.src = `data:image/png;base64,${data}`;
        await image.decode();
        const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
        canvas.getContext('2d').drawImage(image, 0, 0);
        return canvas.toDataURL('image/webp', 0.85).split(',')[1];
      }, png);
      fs.writeFileSync(path.join(out, `${name}.webp`), Buffer.from(webp, 'base64'));
    };
    const visit = async (route) => {
      await page.goto(`${address}${route}#token=${token}`);
      await page.waitForSelector('main');
      await page.waitForLoadState('load');
      await sleep(800);
    };

    for (const [name, route] of [
      ['home', '/'],
      ['board', '/board'],
      ['projects', '/projects'],
      ['project', '/projects/shop'],
      ['mine', '/mine'],
      ['request', `/requests/${request}`],
      ['deliverables', '/deliverables'],
      ['lead', '/lead'],
      ['settings', '/settings'],
      ['docs', '/docs/concepts'],
    ]) {
      await visit(route);
      await take(name);
    }
    await visit('/board');
    await page.locator(`[data-card-id="${approved}"]`).getByRole('button').click();
    await page.getByRole('dialog').waitFor();
    await take('card');
    const stranger = await browser.newPage({ locale: text.locale, viewport: { width: 1100, height: 760 } });
    await stranger.goto(`${address}/`);
    await sleep(1500);
    await take('sign-in', stranger);
    await stranger.close();
    await context.close();
  } finally {
    try {
      wzdr('stop');
    } catch {
      server.kill('SIGKILL');
    }
    if (server.exitCode === null) await new Promise((done) => server.once('exit', done));
  }
}

if (!fs.existsSync(bin)) throw new Error(`no ${bin}: run « make build » first`);
if (fs.existsSync(root)) throw new Error(`${root} exists: remove it first`);
const browser = await chromium.launch(
  process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH ? { executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH } : {},
);
try {
  for (const language of Object.keys(TEXT)) {
    try {
      await demo(language, browser);
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  }
} finally {
  await browser.close();
}
