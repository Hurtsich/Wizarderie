import { expect } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { assertNoHorizontalOverflow, attachPageGuards, Rig, test } from './support';

/** A second git repository beside the rig's own, with one commit: what a project's second repository is. */
function secondRepository(rig: Rig): string {
  const dir = path.join(rig.root, 'second');
  fs.mkdirSync(dir, { recursive: true });
  const git = (args: string[]) =>
    execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@wzdr.invalid', ...args], {
      cwd: dir,
      encoding: 'utf8',
    });
  git(['init', '-q', '-b', 'main']);
  fs.writeFileSync(path.join(dir, 'README.md'), 'second\n');
  git(['add', 'README.md']);
  git(['commit', '-qm', 'start']);
  return dir;
}

test('t09_a_second_repository_is_listed_chosen_on_a_card_and_put_back_without_a_reload', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    // The project's own repository is the rig's folder, named `repo`.
    const added = await page.request.post(rig.url('/api/projects/repo/repos', false), {
      headers: { Authorization: `Bearer ${rig.token}` },
      data: { path: secondRepository(rig), name: 'second' },
    });
    expect(added.ok()).toBeTruthy();

    // The project's page lists it, the project's own first.
    await page.goto(rig.url('/projects/repo'));
    const block = page.locator('[data-component="repositories"]');
    await expect(block.locator('[data-repo]')).toHaveCount(2);
    await expect(block.locator('[data-repo]').first()).toHaveAttribute('data-repo-own', 'true');
    await expect(block.locator('[data-repo="second"]')).toBeVisible();
    await assertNoHorizontalOverflow(page, [1280, 390]);

    // A card created with the select on the second repository shows its label on the tile.
    await page.goto(rig.url('/board'));
    await page.getByRole('button', { name: 'New card' }).click();
    await page.getByLabel('Title').fill('Work in the second');
    await page.getByLabel('Repository').selectOption('second');
    await page.getByRole('button', { name: 'Keep for later' }).click();
    const tile = page.locator('[data-card-id]', { hasText: 'Work in the second' });
    await expect(tile.locator('[data-badge="repo"]')).toHaveText('second');

    // In its panel the select puts it back on the project's own, and the label goes: no reload.
    await tile.getByRole('button', { name: /Work in the second/ }).click();
    const panelSelect = page.getByRole('dialog').getByLabel('Repository');
    await expect(panelSelect).toHaveValue('second');
    await panelSelect.selectOption('');
    await expect(tile.locator('[data-badge="repo"]')).toHaveCount(0);

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
