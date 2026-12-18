// Three of the ten hostile scenarios of the review focus of increment I3 (`docs/plans/I3.md`, §18), played in
// the page: S20, S22 and S26. The ten are `crates/wzdr/tests/e2e_org.rs`; here the user's hand is the page
// itself, on the release binary with the fake harnesses.
import { expect, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { assertNoHorizontalOverflow, attachPageGuards, gotoWithStream, Rig, test, WZDR_BIN } from './support';

interface Made {
  id: number;
}

function envOf(rig: Rig): NodeJS.ProcessEnv {
  return {
    PATH: '/usr/local/bin:/usr/bin:/bin',
    HOME: rig.userHome,
    LANG: 'C.UTF-8',
    WZDR_HOME: rig.home,
    WZDR_FAKE_HARNESS: '1',
  };
}

/** A repository with one commit beside the rig's own, registered by nobody. */
function repository(rig: Rig, name: string): string {
  const dir = path.join(rig.root, name);
  fs.mkdirSync(dir, { recursive: true });
  const git = (args: string[]) => execFileSync('git', args, { cwd: dir, env: envOf(rig) });
  git(['init', '-q', '-b', 'main']);
  git(['config', 'user.name', 'Test']);
  git(['config', 'user.email', 'test@wzdr.invalid']);
  fs.writeFileSync(path.join(dir, 'README.md'), `${name}\n`);
  git(['add', 'README.md']);
  git(['commit', '-qm', 'start']);
  return dir;
}

/** Every answer of 400 or more the page received, as `<status> <method> <path>`: a refusal is part of a scenario. */
function refusals(page: Page): string[] {
  const seen: string[] = [];
  page.on('response', (res) => {
    if (res.status() >= 400) {
      seen.push(`${res.status()} ${res.request().method()} ${new URL(res.url()).pathname}`);
    }
  });
  return seen;
}

/** The page's own errors: a refused request logs one line in the console, and nothing else may. */
function pageErrors(page: Page): string[] {
  const seen: string[] = [];
  page.on('pageerror', (err) => seen.push(err.message));
  page.on('console', (msg) => {
    if (msg.type() === 'error' && !msg.text().startsWith('Failed to load resource')) seen.push(msg.text());
  });
  return seen;
}

test('s20_two_projects_and_a_repository_that_is_one_projects', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const refused = refusals(page);
  const errors = pageErrors(page);
  try {
    const second = repository(rig, 'second');
    const link = path.join(rig.root, 'a-link');
    fs.symlinkSync(rig.repo, link);

    // The user registers a second repository as a second project, by the page's form.
    await page.goto(rig.url('/projects'));
    const form = page.locator('[data-form="create-project"]');
    const register = async (name: string, repo: string) => {
      await form.getByLabel('Name').fill(name);
      await form.getByLabel(/^Repository/).fill(repo);
      await form.getByRole('button', { name: 'Create the project' }).click();
    };
    await register('Second', second);
    await expect(page).toHaveURL(/\/projects\/second$/);
    await expect(page.getByRole('heading', { level: 2, name: 'Second' })).toBeVisible();

    // Then tries the first's repository again: as it is, through a link, with `..`. Each is refused under
    // the field, with the project that has it.
    await page.goto(rig.url('/projects', false));
    const taken = `\`${rig.repo}\` is already the repository of project \`repo\`: a repository is one project's`;
    for (const spelling of [rig.repo, link, `${second}/../repo`]) {
      await register('Again', spelling);
      await expect(form.getByRole('alert')).toHaveText(taken);
      await expect(form.getByLabel(/^Repository/)).toHaveValue(spelling);
    }
    await expect(page.locator('[data-project]')).toHaveCount(2);

    // A card of each: the board draws two lanes, each with its own card.
    rig.wzdrJson<Made>(['card', 'create', 'In the first', '--project', 'repo']);
    const open = rig.wzdrJson<Made>(['card', 'create', 'In the second', '--project', 'second']);
    await gotoWithStream(page, rig.url('/board', false));
    await expect(page.locator('[data-component="lane"]')).toHaveCount(2);
    await expect(page.locator('[data-lane="repo"]')).toContainText('In the first');
    await expect(page.locator('[data-lane="second"]')).toContainText('In the second');
    await expect(page.locator('[data-lane="repo"]')).not.toContainText('In the second');

    // Archiving the second while its card is open: refused where it was asked, with the count.
    await page.goto(rig.url('/projects/second', false));
    await page.getByRole('button', { name: 'Archive the project' }).click();
    await expect(page.getByRole('alert')).toHaveText(
      'project `second` still has 1 open card(s): archive them or finish them first',
    );
    // Once it is closed, the archive passes.
    rig.wzdr(['card', 'archive', String(open.id)]);
    await page.getByRole('button', { name: 'Archive the project' }).click();
    await expect(page.locator('[data-badge="archived"]')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Bring the project back' })).toBeVisible();

    // One board and no lane.
    await gotoWithStream(page, rig.url('/board', false));
    await expect(page.getByText('In the first')).toBeVisible();
    await expect(page.locator('[data-component="lane"]')).toHaveCount(0);
    await expect(page.getByText('In the second')).toHaveCount(0);

    // Its repository is still its own: registering it again names the archived project.
    await page.goto(rig.url('/projects', false));
    await register('Third', second);
    await expect(form.getByRole('alert')).toHaveText(
      `\`${second}\` is already the repository of project \`second\`: a repository is one project's; ` +
        'bring it back with `wzdr project unarchive second`',
    );

    await assertNoHorizontalOverflow(page);
    expect(refused).toEqual([
      '409 POST /api/projects',
      '409 POST /api/projects',
      '409 POST /api/projects',
      '409 POST /api/projects/second/archive',
      '409 POST /api/projects',
    ]);
    expect(errors).toEqual([]);
  } finally {
    await rig.stop();
  }
});

test('s22_the_specification_crossed', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const refused = refusals(page);
  const errors = pageErrors(page);
  try {
    const leadToken = fs.readFileSync(path.join(rig.home, 'lead.token'), 'utf8').trim();
    const specUrl = rig.url('/api/projects/repo/spec', false);
    const versions = async () => {
      const res = await page.request.get(`${specUrl}/versions`, {
        headers: { Authorization: `Bearer ${rig.token}` },
      });
      return (await res.json()) as { version: number; author: string; note: string }[];
    };

    // Version 1, written in the page; the user and the lead both start from it.
    await page.goto(rig.url('/projects/repo'));
    await page.getByRole('button', { name: 'Write the first version' }).click();
    const area = page.getByLabel(/^Specification \(Markdown\)/);
    await area.fill('A board of cards.\n');
    await page.getByLabel(/^What changed/).fill('the first');
    await page.getByRole('button', { name: 'Save as version 1' }).click();
    await expect(page.locator('[data-version="1"]')).toBeVisible();

    // The user edits. The lead's save reaches the server while the user's is on its way: the page's request
    // is held until the lead's is answered, so the server judges the user's against version 2.
    await page.getByRole('button', { name: 'Edit' }).click();
    const draft = 'A board of cards.\nWith a home page.\n';
    await area.fill(draft);
    await page.getByLabel(/^What changed/).fill('a home page');
    let held = 0;
    await page.route('**/api/projects/repo/spec', async (route) => {
      if (route.request().method() !== 'PUT' || held > 0) return route.continue();
      held += 1;
      const theirs = await fetch(specUrl, {
        method: 'PUT',
        headers: { Authorization: `Bearer ${leadToken}`, 'Content-Type': 'application/json' },
        body: JSON.stringify({ text: 'A board of cards.\nWith lanes.\n', base_version: 1, note: 'lanes' }),
      });
      expect(theirs.status).toBe(200);
      return route.continue();
    });
    await page.getByRole('button', { name: 'Save as version 2' }).click();

    // The user's save is the 409, nothing written: version 2 is the lead's.
    const banner = page.locator('[data-spec-banner]');
    await expect(banner).toContainText('saved version 2 while you were editing; your draft started from version 1');
    expect(refused).toEqual(['409 PUT /api/projects/repo/spec']);
    expect((await versions()).map((v) => [v.version, v.author, v.note])).toEqual([
      [2, 'lead', 'lanes'],
      [1, 'user', 'the first'],
    ]);
    // The page keeps the draft and shows the lead's change since the base; saving waits for the user's word.
    await expect(area).toHaveValue(draft);
    await expect(banner).toContainText('Their note: lanes');
    await expect(banner.locator('[data-diff-line="added"]')).toHaveText(/With lanes\./);
    await expect(banner.locator('[data-diff-line="added"]')).toHaveCount(1);
    await expect(page.getByRole('button', { name: /^Save as version/ })).toBeDisabled();

    // The user drops the draft: the text is the lead's, and no version was written by it.
    await banner.getByRole('button', { name: 'Drop my changes' }).click();
    await expect(banner).toHaveCount(0);
    await expect(page.locator('[data-spec-text]')).toContainText('With lanes.');
    await expect(page.locator('[data-spec-text]')).not.toContainText('With a home page.');
    // The text as it is cannot be saved again: nothing to save, so no version.
    await page.getByRole('button', { name: 'Edit' }).click();
    await expect(page.getByRole('button', { name: /^Save as version/ })).toBeDisabled();
    await page.getByRole('button', { name: 'Cancel' }).click();
    expect(await versions()).toHaveLength(2);

    // Restoring version 1: version 3, holding the first text; the history has three.
    await page.locator('[data-version="1"]').getByRole('button', { name: 'Version 1' }).click();
    await page.getByRole('button', { name: 'Restore version 1' }).click();
    await expect(page.locator('[data-version="3"]')).toContainText('restores version 1');
    await expect(page.locator('[data-version]')).toHaveCount(3);
    await expect(page.locator('[data-spec-text]')).toContainText('A board of cards.');
    await expect(page.locator('[data-spec-text]')).not.toContainText('With lanes.');
    expect((await versions()).map((v) => v.version)).toEqual([3, 2, 1]);

    await assertNoHorizontalOverflow(page);
    expect(refused).toEqual(['409 PUT /api/projects/repo/spec']);
    expect(errors).toEqual([]);
  } finally {
    await rig.stop();
  }
});

test('s26_the_assistant_on_a_new_home', async ({ page }) => {
  const rig = await Rig.create();
  const guards = attachPageGuards(page);
  try {
    // A board the assistant has not seen: the home page opens on what is left to do, in the six steps' order.
    await page.goto(rig.url('/'));
    const block = page.locator('[data-block="setup"]');
    await expect(block.locator('[data-setup-step]')).toHaveCount(6);
    const order = await block
      .locator('[data-setup-step]')
      .evaluateAll((steps) => steps.map((step) => step.getAttribute('data-setup-step')));
    expect(order).toEqual(['sandbox', 'git', 'lead', 'agents', 'roles', 'project']);
    await expect(block.locator('[data-setup-step="project"]')).toHaveAttribute('data-setup-done', 'false');
    await expect(block.locator('[data-setup-step="lead"]')).toHaveAttribute('data-setup-done', 'false');
    await expect(block).toContainText('Run wzdr setup in a terminal.');

    // The assistant runs in a terminal, every default taken. It starts the server again, on its port: the
    // page is away meanwhile.
    await page.goto('about:blank');
    execFileSync(WZDR_BIN, ['setup', '--yes', '--lead', 'fake'], { cwd: rig.repo, env: envOf(rig), stdio: 'ignore' });
    expect(rig.wzdr(['setup', '--status']).split('\n').filter((line) => line.startsWith('[x] '))).toHaveLength(6);

    // The installation is complete: the home page has no block.
    await gotoWithStream(page, rig.url('/', false));
    await expect(page.locator('[data-page="home"]')).toBeVisible();
    await expect(block).toHaveCount(0);

    // A harness a role runs on is not available: the block is back, without a reload, with the command that
    // mends it.
    rig.wzdr(['role', 'set', 'qc', '--harness', 'hermes']);
    const roles = block.locator('[data-setup-step="roles"]');
    await expect(roles).toHaveAttribute('data-setup-done', 'false');
    const mends = 'wzdr role set qc --harness <id>, or wzdr harness login hermes';
    await expect(roles).toContainText('no harness for: qc (hermes)');
    await expect(roles).toContainText(mends);
    await expect(roles.getByRole('button', { name: `Copy command: ${mends}` })).toBeVisible();
    for (const done of ['sandbox', 'git', 'lead', 'agents', 'project']) {
      await expect(block.locator(`[data-setup-step="${done}"]`)).toHaveAttribute('data-setup-done', 'true');
    }
    // Mended: the block leaves the page by itself.
    rig.wzdr(['role', 'set', 'qc', '--harness', 'fake-oneshot']);
    await expect(block).toHaveCount(0);

    await assertNoHorizontalOverflow(page);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
