import { expect, test } from '@playwright/test';

// Skipped until the page is served by `wzdr serve` (card C14 of the plan of I1).
test.fixme('the page says the name of the tool', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading')).toBeVisible();
});
