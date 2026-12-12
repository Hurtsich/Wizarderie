import { expect } from '@playwright/test';
import { attachPageGuards, Rig, test } from './support';

test('the page says the name of the tool', async ({ page }) => {
  const rig = await Rig.create();
  const guards = attachPageGuards(page);
  try {
    await page.goto(rig.url());
    await expect(page.getByRole('heading', { name: 'wzdr' })).toBeVisible();
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
