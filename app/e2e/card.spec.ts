import { expect, test } from '@playwright/test';
import { attachPageGuards, Rig } from './support';

interface CreatedCard {
  id: number;
}

test('8: panel of a held card shows why; freezing shows badge and reason', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const card = rig.wzdrJson<CreatedCard>([
      'card',
      'create',
      'Held card',
      '--status',
      'todo',
    ]);

    await page.goto(rig.url(true));
    const tile = page.locator(`[data-card-id="${card.id}"]`);
    await expect(tile).toBeVisible();

    await tile.getByRole('button').click();
    const panel = page.getByRole('dialog');
    await expect(panel).toBeVisible();

    const whyLine = panel.locator('[data-why-code]');
    await expect(whyLine).toBeVisible();
    await expect(whyLine).not.toBeEmpty();

    await panel.getByRole('button', { name: 'Freeze' }).click();
    await panel.getByPlaceholder('Reason for freezing...').fill('Waiting on spec');
    await panel.locator('form button[type="submit"]').filter({ hasText: 'Freeze' }).click();

    await expect(panel.locator('[data-panel-frozen="true"]')).toContainText('Waiting on spec');
    await expect(panel.locator('[data-why-code="frozen"]')).toBeVisible();

    const frozenBadge = tile.locator('[data-badge="frozen"]');
    await expect(frozenBadge).toBeVisible();
    await expect(frozenBadge).toHaveAttribute('title', 'Waiting on spec');

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('9: validate an approved card; it reaches done and shows merged when the queue passes', async ({ page }) => {
  const rig = await Rig.create({
    withProject: true,
    fakeHarness: true,
    verifyCmd: 'true',
  });
  const guards = attachPageGuards(page);
  try {
    const card = rig.wzdrJson<CreatedCard>([
      'card',
      'create',
      'Mergeable card',
      '-d',
      'Work.\n\nfake:\ncommit notes/merged.txt merged work\ncomment ready\nmove review\n',
      '--assignee',
      'worker',
      '--reviewer',
      'user',
      '--status',
      'todo',
    ]);

    await page.goto(rig.url(true));
    const inReview = page.locator(`[data-column="review"] [data-card-id="${card.id}"]`);
    await expect(inReview).toBeVisible({ timeout: 15_000 });

    rig.wzdr(['card', 'review', String(card.id), 'approve', '-m', 'LGTM']);

    await inReview.getByRole('button').click();
    const panel = page.getByRole('dialog');
    await expect(panel).toBeVisible();

    const validateBtn = panel.getByRole('button', { name: 'Validate' });
    await expect(validateBtn).toBeVisible();
    await validateBtn.click();

    const inDone = page.locator(`[data-column="done"] [data-card-id="${card.id}"]`);
    await expect(inDone).toBeVisible({ timeout: 10_000 });

    const mergedBadge = inDone.locator('[data-badge="merged"]');
    await expect(mergedBadge).toBeVisible({ timeout: 20_000 });

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
