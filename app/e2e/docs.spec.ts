import { expect } from '@playwright/test';
import { attachPageGuards, gotoWithStream, Rig, test } from './support';

test('t06_docs_tab_renders_tables_follows_links_and_searches_offline', async ({ page }) => {
  const rig = await Rig.create();
  const guards = attachPageGuards(page);
  const appOrigin = new URL(rig.url()).origin;

  await page.route('**/*', (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== appOrigin) {
      return route.abort();
    }
    return route.continue();
  });

  try {
    await gotoWithStream(page, rig.url('/'));
    await page.getByRole('link', { name: 'Docs' }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'wzdr guide' })).toBeVisible();

    await page.getByRole('button', { name: 'Command line' }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Command line' })).toBeVisible();
    await expect(page.locator('article table').first()).toBeVisible();

    await page.locator('article').getByRole('button', { name: 'Workflow' }).first().click();
    await expect(page).toHaveURL(/\/docs\/reference\/workflow$/);
    await expect(page.getByRole('heading', { level: 1, name: 'Workflow' })).toBeVisible();

    const searchInput = page.getByLabel('Search documentation');
    await searchInput.fill('worktree');
    const firstHit = page.locator('aside ul button').first();
    await expect(firstHit).toBeVisible();
    const hitTitle = await firstHit.locator('span').first().textContent();
    await firstHit.click();
    await expect(page.getByRole('heading', { level: 1, name: hitTitle?.trim() ?? '' })).toBeVisible();

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
