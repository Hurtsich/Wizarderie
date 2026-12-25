// The scenarios of increment I4 that a person sees in the page (its plan, §18): S32, S33's last clause,
// S36 and S37. Their other clauses are `crates/wzdr/tests/e2e_ops.rs`, on the same release binary.
import { expect, type Page } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { attachPageGuards, gotoWithStream, openSettingsTab, Rig, test } from './support';

interface Card {
  id: number;
}

interface Run {
  id: number;
  harness?: string | null;
}

const SLOW = { timeout: 20_000 };
/** The server believes a passed sandbox self-test for fifteen seconds, and a failed one for sixty. */
const SANDBOX_OPENS = { timeout: 30_000 };
const SANDBOX_CLOSES = { timeout: 90_000 };
const SYSTEM_PATH = '/usr/local/bin:/usr/bin:/bin';
const DOCS = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../docs');
/** The guide's pages, by their files; and the reference the tab shows (plan of I4, §5). */
const GUIDE = fs.readdirSync(path.join(DOCS, 'guide', 'en')).map((file) => file.replace(/\.md$/, ''));
const REFERENCE = [
  'workflow',
  'cli',
  'deliverables',
  'security',
  'upgrading',
  'macos',
  'harnesses/claude-code',
  'harnesses/hermes',
  'harnesses/agy',
  'harnesses/README',
];

const agentCard = (rig: Rig, title: string, script: string, ...more: string[]): number =>
  rig.wzdrJson<Card>(['card', 'create', title, '-d', `fake:\n${script}\n`, '--assignee', 'worker', ...more]).id;

const runsOf = (rig: Rig, card: number): Run[] =>
  rig.wzdrJson<Array<Run & { card_id: number }>>(['runs']).filter((run) => run.card_id === card);

const incident = (page: Page, kind: string) => page.locator(`[data-incident-kind="${kind}"]`);

test('s32_incidents_open_and_close_by_themselves_and_the_tab_s_mark_follows', async ({ page }) => {
  // No restart anywhere: the server believes a passed self-test of the sandbox for fifteen seconds
  // only, and the page reads the incidents again while it is open — an incident that opens or closes
  // while the server runs is found by the page's own read, within the waits named below.
  test.setTimeout(240_000);
  // The sandbox's program is one that refuses while a file says so, first on the server's PATH —
  // from its start: the rig is served with that PATH.
  const tmpParent = path.join(path.dirname(fileURLToPath(import.meta.url)), '../../.tmp');
  fs.mkdirSync(tmpParent, { recursive: true });
  const bin = fs.mkdtempSync(path.join(tmpParent, 's32-bin-'));
  const broken = path.join(bin, 'sandbox-is-broken');
  const bwrap = SYSTEM_PATH.split(':')
    .map((folder) => path.join(folder, 'bwrap'))
    .find((file) => fs.existsSync(file));
  fs.writeFileSync(
    path.join(bin, 'bwrap'),
    `#!/bin/sh\nif [ -e '${broken}' ] && [ "$1" != --version ]; then echo 'bwrap: Permission denied' >&2; exit 1; fi\n` +
      `exec '${bwrap}' "$@"\n`,
    { mode: 0o755 },
  );
  const rig = await Rig.create({ withProject: true, fakeHarness: true, pathFirst: bin });
  try {
    for (const role of ['qc', 'researcher']) rig.wzdr(['role', 'set', role, '--harness', 'fake']);
    rig.wzdr(['role', 'set', 'second', '--duty', 'work', '--harness', 'fake-oneshot']);

    const guards = attachPageGuards(page);
    const dot = page.getByTestId('settings-incident-dot');
    await gotoWithStream(page, rig.url('/settings/incidents'));
    await expect(page.getByTestId('incidents-empty')).toBeVisible();
    await expect(dot).toHaveCount(0);

    // A card that fails for good, whose second try also tells that the window is open again.
    const failed = agentCard(
      rig,
      'Never hands over',
      'comment I stop here\nnext\nquota five_hour 0.1 allowed\nmove review',
      '--reviewer',
      'user',
      '--status',
      'todo',
    );
    await expect(incident(page, 'run_failed')).toContainText(`wzdr card relaunch ${failed}`, SLOW);
    await expect(dot).toBeVisible();
    const lost = runsOf(rig, failed)[0].id;

    // A harness whose sessions die three times in a row, and another that says its window is spent.
    for (const n of [1, 2, 3]) {
      const card = agentCard(rig, `Its harness dies, ${n}`, 'exit 7\nnext\nmove review', '--reviewer', 'user');
      rig.wzdr(['card', 'edit', String(card), '--assignee', 'second']);
      rig.wzdr(['card', 'move', String(card), 'todo']);
    }
    await expect(incident(page, 'harness_suspended')).toContainText('fake-oneshot', SLOW);
    agentCard(rig, 'Says it is spent', 'quota five_hour 1 rejected\nmove review', '--reviewer', 'user', '--status', 'todo');
    await expect(incident(page, 'limit_reached')).toContainText('fake', SLOW);

    // The sandbox stops working while the server runs: the page's own read finds it, no restart.
    await page.goto('about:blank');
    fs.writeFileSync(broken, '');
    await gotoWithStream(page, rig.url('/settings/incidents'));
    await expect(incident(page, 'sandbox_unavailable')).toContainText('Permission denied', SANDBOX_OPENS);
    await expect(page.locator('[data-incident-kind]')).toHaveCount(4);
    await expect(dot).toBeVisible();

    // Each is gone with its cause. Two causes are ended from their own row:
    await incident(page, 'harness_suspended').getByRole('button', { name: 'Resume', exact: true }).click();
    await expect(incident(page, 'harness_suspended')).toHaveCount(0, SLOW);
    await incident(page, 'run_failed').getByRole('button', { name: 'Relaunch', exact: true }).click();
    await expect(incident(page, 'run_failed')).toHaveCount(0, SLOW);
    await expect(page.locator('[data-incident-kind]')).toHaveCount(2);
    // no row has a way to put it away: what is left is the sandbox's and the window's to end.
    await expect(page.locator('[data-incident-kind]').getByRole('button', { name: /dismiss|acknowledge/i })).toHaveCount(0);

    await page.goto('about:blank');
    fs.rmSync(broken);
    await gotoWithStream(page, rig.url('/settings/incidents'));
    // The card that was relaunched runs at last, and its stream says that the window is open again.
    // The sandbox's failure is believed for sixty seconds: the page's own read closes it after that.
    await expect(page.getByTestId('incidents-empty')).toBeVisible(SANDBOX_CLOSES);
    await expect(dot).toHaveCount(0);

    // What failed is still listed under the open ones, whatever became of the card since.
    await expect(page.locator(`[data-recent-run="${lost}"]`)).toBeVisible();
    guards.assertClean();
  } finally {
    await rig.stop();
    fs.rmSync(bin, { recursive: true, force: true });
  }
});

test('s33_an_agent_s_token_shows_no_tab_and_the_address_draws_the_home_page', async ({ page }) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  try {
    // The agent's own hands: a hook its commit runs in the sandbox leaves its token in the card's folder.
    const work = path.join(rig.home, 'projects', 'repo', 'work');
    fs.writeFileSync(
      path.join(rig.repo, '.git', 'hooks', 'post-commit'),
      `#!/bin/sh\nprintf '%s' "$WZDR_TOKEN" > "$(ls -d '${work}'/"$WZDR_CARD"-*)/token"\n`,
      { mode: 0o755 },
    );
    const card = agentCard(rig, 'Reaches for more', 'commit a.txt a\nsleep 60000', '--status', 'todo');
    const left = () => {
      const folder = fs.existsSync(work) && fs.readdirSync(work).find((name) => name.startsWith(`${card}-`));
      const file = folder ? path.join(work, folder, 'token') : '';
      return file && fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '';
    };
    await expect.poll(() => left().length, SLOW).toBe(64);

    const asked: string[] = [];
    page.on('request', (request) => asked.push(new URL(request.url()).pathname));
    const guards = attachPageGuards(page);
    for (const address of ['/settings', '/settings/incidents', '/settings/timeline']) {
      await page.goto(`${rig.url(address, false)}#token=${left()}`);
      await expect(page.locator('[data-page="home"]')).toBeVisible();
      await expect(page.locator('[data-page="settings"]')).toHaveCount(0);
      await expect(page.getByRole('navigation').getByRole('link', { name: /^Board/ })).toBeVisible();
      await expect(page.getByRole('navigation').getByRole('link', { name: /^Settings/ })).toHaveCount(0);
    }
    // The page asked nothing it would be refused.
    expect(asked.filter((route) => route.startsWith('/api/ops') || route === '/api/config')).toEqual([]);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('s36_settings_changed_in_the_page_hold_for_the_next_card_and_are_the_user_s_alone', async ({
  page,
  context,
}) => {
  test.setTimeout(120_000);
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  try {
    rig.wzdr(['role', 'set', 'qc', '--harness', 'fake-oneshot']);
    const guards = attachPageGuards(page);
    await gotoWithStream(page, rig.url('/settings/roles'));
    const row = (name: string) => page.locator(`[data-role-row="${name}"]`);
    const form = (name: string) => page.locator(`[data-role-form="${name}"]`);

    // The role moved to another harness, with another model.
    await row('worker').getByRole('button', { name: 'Edit' }).click();
    await form('worker').getByLabel('Harness').selectOption('fake-oneshot');
    await form('worker').getByLabel('Model').fill('a-small-one');
    await form('worker').getByRole('button', { name: 'Save role' }).click();
    await expect(form('worker')).toHaveCount(0);
    await expect(row('worker')).toContainText('fake-oneshot');
    await expect(row('worker')).toContainText('a-small-one');

    // The rule: from now on a reviewer is of another harness than the author.
    await openSettingsTab(page, 'general');
    await page.getByLabel('Cross-harness review').selectOption('require');
    await expect.poll(() => rig.wzdrJson<{ cross_harness: string }>(['setting', 'list']).cross_harness).toBe('require');

    // The next card runs on the new harness, and its review waits: `qc` is of the same one.
    const card = agentCard(
      rig,
      'On the new harness',
      'commit a.txt a\nmove review\nreview approve read',
      '--status',
      'todo',
    );
    const why = (id: number) => rig.wzdrJson<{ why: { code: string } }>(['why', String(id)]).why.code;
    await expect.poll(() => why(card), SLOW).toBe('no_independent_reviewer');
    expect(runsOf(rig, card).map((run) => run.harness)).toEqual(['fake-oneshot']);

    // The pause, ticked in the page: nothing starts, the review whose reviewer is now of another
    // harness included; unticked, it goes on.
    // (`click`, not `check`: the box is ticked by the board's answer, not by the hand.)
    await page.getByLabel('Pause dispatcher').click();
    await expect(page.getByLabel('Pause dispatcher')).toBeChecked();
    await openSettingsTab(page, 'roles');
    await row('qc').getByRole('button', { name: 'Edit' }).click();
    await form('qc').getByLabel('Harness').selectOption('fake');
    await form('qc').getByRole('button', { name: 'Save role' }).click();
    await expect(form('qc')).toHaveCount(0);
    await expect.poll(() => why(card), SLOW).toBe('paused');
    expect(runsOf(rig, card)).toHaveLength(1);
    await openSettingsTab(page, 'general');
    await page.getByLabel('Pause dispatcher').click();
    await expect(page.getByLabel('Pause dispatcher')).not.toBeChecked();
    await expect.poll(() => why(card), SLOW).toBe('awaiting_validation');
    guards.assertClean();

    // A role with no network on a harness that needs it: the route's sentence at its field, the form
    // still open on what was typed, and nothing saved. (The 400 is the point: no guard on this part.)
    await openSettingsTab(page, 'roles');
    await row('worker').getByRole('button', { name: 'Edit' }).click();
    await form('worker').getByLabel('Harness').selectOption('claude-code');
    await form('worker').getByLabel('Network').selectOption('none');
    await form('worker').getByRole('button', { name: 'Save role' }).click();
    const alert = form('worker').getByRole('alert');
    await expect(alert).toContainText('claude-code');
    // At the field: the alert is in the block of the network's own control.
    await expect(form('worker').getByLabel('Network').locator('xpath=..').getByRole('alert')).toHaveCount(1);
    await expect(form('worker').getByLabel('Network')).toHaveValue('none');
    const saved = rig.wzdrJson<Array<{ name: string; harness: string }>>(['role', 'list']);
    expect(saved.find((role) => role.name === 'worker')?.harness).toBe('fake-oneshot');

    // The lead opens the same pages: every value, and no control that saves.
    const lead = await context.newPage();
    const leadGuards = attachPageGuards(lead);
    const token = fs.readFileSync(path.join(rig.home, 'lead.token'), 'utf8').trim();
    await gotoWithStream(lead, `${rig.url('/settings/general', false)}#token=${token}`);
    await expect(lead.getByLabel('Cross-harness review')).toHaveValue('require');
    const panel = lead.locator('#settings-tabpanel');
    for (const tab of ['general', 'roles', 'harnesses', 'configuration', 'incidents', 'diagnostic']) {
      await openSettingsTab(lead, tab);
      await expect(panel.locator(`[data-settings-tab="${tab}"]`)).toBeVisible();
      await expect(panel.getByRole('button', { name: /Save|New role|Resume|Relaunch/ })).toHaveCount(0);
      // What is a choice of this browser alone — the language, the theme — is not a setting.
      if (tab === 'general') {
        await expect(lead.getByLabel('Cross-harness review')).toBeDisabled();
        await expect(lead.getByLabel('Pause dispatcher')).toBeDisabled();
      }
    }
    leadGuards.assertClean();
  } finally {
    await rig.stop();
  }
});

/** What a page of the documentation holds in its file: its first heading and how many tables. */
function source(file: string): { title: string; tables: number } {
  let fenced = false;
  let tables = 0;
  let title = '';
  for (const line of fs.readFileSync(path.join(DOCS, file), 'utf8').split('\n')) {
    if (line.trimStart().startsWith('```')) fenced = !fenced;
    else if (!fenced && /^\|[\s:|-]+\|\s*$/.test(line)) tables += 1;
    else if (!fenced && !title && line.startsWith('# ')) title = line.slice(2).replaceAll('`', '').trim();
  }
  return { title, tables };
}

test('s37_the_documentation_is_whole_offline_in_two_languages', async ({ page }) => {
  test.setTimeout(120_000);
  const rig = await Rig.create();
  try {
    const guards = attachPageGuards(page);
    const own = new URL(rig.url()).origin;
    // Every address but the application's is refused, and counted: a page that asked for one is red.
    const elsewhere: string[] = [];
    await page.route('**/*', (route) => {
      const { origin } = new URL(route.request().url());
      if (origin === own) return route.continue();
      elsewhere.push(route.request().url());
      return route.abort();
    });
    const article = page.locator('article');
    const drawn = async (file: string) => {
      const { title, tables } = source(file);
      await expect(article.locator('h1').first(), file).toContainText(title);
      await expect(article.locator('table'), `${file}: its tables`).toHaveCount(tables);
      // A table that is not drawn as one shows its bars.
      await expect(article.locator('p', { hasText: /^\|.*\|/ }), `${file}: raw bars`).toHaveCount(0);
    };
    const display = page.getByRole('button', { name: /^(Display|Affichage)$/ });
    const speak = async (language: 'English' | 'Français') => {
      await display.click();
      await page.getByRole('button', { name: language, exact: true }).click();
      await page.keyboard.press('Escape');
    };

    await gotoWithStream(page, rig.url('/docs'));
    for (const [language, name] of [
      ['en', 'English'],
      ['fr', 'Français'],
    ] as const) {
      await speak(name);
      for (const id of GUIDE) {
        await page.goto(rig.url(`/docs/${id}`, false));
        await drawn(`guide/${language}/${id}.md`);
      }
    }
    for (const id of REFERENCE) {
      await page.goto(rig.url(`/docs/reference/${id}`, false));
      await drawn(`${id}.md`);
    }

    // The pictures of the guide are part of the application: each one of the screens' page arrives.
    await page.goto(rig.url('/docs/screens', false));
    await drawn('guide/fr/screens.md');
    const pictures = article.locator('img');
    await expect(pictures).toHaveCount(12);
    for (const picture of await pictures.all()) {
      await picture.scrollIntoViewIfNeeded();
      await expect.poll(() => picture.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
    }

    // The language switched on a page keeps the page.
    await page.goto(rig.url('/docs/upgrading', false));
    await drawn('guide/fr/upgrading.md');
    await speak('English');
    await drawn('guide/en/upgrading.md');
    await expect(page).toHaveURL(/\/docs\/upgrading$/);

    // A link of one page lands on a heading of another.
    await page.goto(rig.url('/docs/concepts', false));
    const link = /\[([^\]]+)\]\(\.\.\/\.\.\/workflow\.md#([a-z0-9-]+)\)/.exec(
      fs.readFileSync(path.join(DOCS, 'guide/en/concepts.md'), 'utf8').replaceAll('\n', ' '),
    );
    const [, words, anchor] = link ?? [];
    await article.getByRole('button', { name: words, exact: true }).click();
    await expect(page).toHaveURL(new RegExp(`/docs/reference/workflow#${anchor}$`));
    await expect(page.locator(`#${anchor}`)).toBeInViewport();

    // The search finds a page by a word of its text, in the language of the page.
    const search = page.getByLabel('Search documentation');
    await search.fill('worktree');
    const hits = page.locator('aside').first().locator('ul button');
    await expect(hits.first()).toContainText(/worktree/i);
    await search.fill('zyxwvutsrq');
    await expect(hits).toHaveCount(0);

    expect(elsewhere, 'addresses outside the application').toEqual([]);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
