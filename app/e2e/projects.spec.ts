import { expect } from '@playwright/test';
import { assertNoHorizontalOverflow, attachPageGuards, Rig, test } from './support';

test('t09_write_two_versions_open_a_change_restore_then_cross_with_another_save', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    // The project of the rig is the folder's: `wzdr init` named it `repo`.
    await page.goto(rig.url('/projects'));
    const tile = page.locator('[data-project="repo"]');
    await expect(tile).toBeVisible();
    await tile.getByRole('link', { name: 'repo' }).click();
    await expect(page.getByRole('heading', { level: 2, name: 'repo' })).toBeVisible();

    // A first version, then a second.
    await page.getByRole('button', { name: 'Write the first version' }).click();
    await page.getByLabel(/^Specification \(Markdown\)/).fill('# Spec\n\nOne line.\n');
    await page.getByLabel(/^What changed/).fill('first draft');
    await page.getByRole('button', { name: 'Save as version 1' }).click();
    await expect(page.locator('[data-version="1"]')).toBeVisible();

    await page.getByRole('button', { name: 'Edit' }).click();
    await page.getByLabel(/^Specification \(Markdown\)/).fill('# Spec\n\nOne line.\n\nA second paragraph.\n');
    await page.getByLabel(/^What changed/).fill('adds a paragraph');
    await page.getByRole('button', { name: 'Save as version 2' }).click();
    await expect(page.locator('[data-version="2"]')).toBeVisible();
    await expect(page.locator('[data-spec-text]')).toContainText('A second paragraph.');

    // The history, newest first; version 2 opens on what it added.
    await expect(page.locator('[data-version]')).toHaveCount(2);
    await expect(page.locator('[data-version]').first()).toHaveAttribute('data-version', '2');
    await page.locator('[data-version="2"]').getByRole('button', { name: 'Version 2' }).click();
    await expect(page.locator('[data-version="2"] [data-diff-line="added"]').first()).toBeVisible();

    // The first version's change is the whole text, against nothing; restore it: version 3.
    await page.locator('[data-version="1"]').getByRole('button', { name: 'Version 1' }).click();
    await expect(page.locator('[data-version="1"] [data-diff-line="added"]').first()).toBeVisible();
    await page.getByRole('button', { name: 'Restore version 1' }).click();
    await expect(page.locator('[data-version="3"]')).toBeVisible();
    await expect(page.locator('[data-version="3"]')).toContainText('restores version 1');
    await expect(page.locator('[data-spec-text]')).not.toContainText('A second paragraph.');

    // The editor open, somebody else saves through the API: the banner, and the draft kept.
    await page.getByRole('button', { name: 'Edit' }).click();
    const area = page.getByLabel(/^Specification \(Markdown\)/);
    await area.fill('# Spec\n\nOne line.\n\nMy own addition.\n');
    const other = await page.request.put(rig.url('/api/projects/repo/spec', false), {
      headers: { Authorization: `Bearer ${rig.token}` },
      data: { text: '# Spec\n\nOne line, reworded.\n', base_version: 3, note: 'reworded' },
    });
    expect(other.ok()).toBeTruthy();
    const banner = page.locator('[data-spec-banner]');
    await expect(banner).toContainText('saved version 4 while you were editing');
    await expect(banner.locator('[data-diff-line="added"]')).toContainText('One line, reworded.');
    await expect(page.getByRole('button', { name: /^Save as version/ })).toBeDisabled();
    await expect(area).toHaveValue('# Spec\n\nOne line.\n\nMy own addition.\n');

    // Carried over: the base is version 4, and the save is version 5.
    await page.getByRole('button', { name: 'I carried it over' }).click();
    await expect(banner).toHaveCount(0);
    await page.getByRole('button', { name: 'Save as version 5' }).click();
    await expect(page.locator('[data-version="5"]')).toBeVisible();
    await expect(page.locator('[data-spec-text]')).toContainText('My own addition.');

    await assertNoHorizontalOverflow(page);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t03_how_a_project_merges_is_switched_in_its_page_and_read_back', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await page.goto(rig.url('/projects/repo'));
    const choice = page.getByRole('combobox', { name: 'Merges' });
    await expect(choice).toHaveValue('local');
    const saved = page.waitForResponse(
      (r) => r.url().endsWith('/api/projects/repo') && r.request().method() === 'PATCH',
    );
    await choice.selectOption('pull_request');
    expect((await saved).ok()).toBeTruthy();
    await page.reload();
    await expect(choice).toHaveValue('pull_request');
    await assertNoHorizontalOverflow(page);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t10_the_browser_back_and_forward_ask_before_a_draft_is_lost', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  const asked: string[] = [];
  let leave = false;
  page.on('dialog', (dialog) => {
    asked.push(dialog.message());
    void (leave ? dialog.accept() : dialog.dismiss());
  });
  const place = () =>
    page.evaluate(() => [window.location.pathname, (window.history.state as { idx?: number } | null)?.idx]);
  const go = (steps: number) => page.evaluate((n) => window.history.go(n), steps);
  try {
    // The first entry is the one opened with a token in its address; then the project, the board and home.
    await page.goto(rig.url('/projects'));
    await page.locator('[data-project="repo"]').getByRole('link', { name: 'repo' }).click();
    await expect(page.getByRole('heading', { level: 2, name: 'repo' })).toBeVisible();
    await page.getByRole('link', { name: 'Board', exact: true }).click();
    await page.getByRole('link', { name: 'Home', exact: true }).click();
    await go(-2);
    await expect.poll(place).toEqual(['/projects/repo', 1]);

    // An editor left as it was asks nothing.
    await page.getByRole('button', { name: 'Write the first version' }).click();
    await go(-1);
    await expect.poll(place).toEqual(['/projects', 0]);
    await go(1);
    await expect.poll(place).toEqual(['/projects/repo', 1]);
    expect(asked).toEqual([]);

    await page.getByRole('button', { name: 'Write the first version' }).click();
    const area = page.getByLabel(/^Specification \(Markdown\)/);
    await area.fill('# A draft\n');
    // Back, forward, and a jump of two entries: each one asks once, and staying keeps the text and the place.
    for (const [index, steps] of [-1, 1, 2].entries()) {
      await go(steps);
      await expect.poll(() => asked.length).toBe(index + 1);
      await expect.poll(place).toEqual(['/projects/repo', 1]);
      await expect(area).toHaveValue('# A draft\n');
    }
    expect(asked[0]).toContain('unsaved draft');

    // Leaving goes one entry back, once.
    leave = true;
    await go(-1);
    await expect.poll(place).toEqual(['/projects', 0]);
    await expect(page.locator('[data-project="repo"]')).toBeVisible();
    expect(asked).toHaveLength(4);

    // What was ahead is still there, and a saved draft or a dropped one asks nothing.
    await go(1);
    await expect.poll(place).toEqual(['/projects/repo', 1]);
    await page.getByRole('button', { name: 'Write the first version' }).click();
    await area.fill('# Saved\n');
    await page.getByRole('button', { name: 'Save as version 1' }).click();
    await expect(page.locator('[data-version="1"]')).toBeVisible();
    await go(1);
    await expect.poll(place).toEqual(['/board', 2]);
    await go(-1);
    await page.getByRole('button', { name: 'Edit' }).click();
    await area.fill('# Dropped\n');
    await page.getByRole('button', { name: 'Cancel' }).click();
    await go(2);
    await expect.poll(place).toEqual(['/', 3]);
    expect(asked).toHaveLength(4);

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
