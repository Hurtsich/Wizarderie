import { expect, test } from '@playwright/test';
import { attachPageGuards, Rig } from './support';

test('the page says the name of the tool', async ({ page }) => {
  const rig = await Rig.create();
  const guards = attachPageGuards(page);
  try {
    await page.goto(rig.url(true));
    await expect(page.getByRole('heading', { name: 'wzdr' })).toBeVisible();
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
