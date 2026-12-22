import { expect } from '@playwright/test';
import { assertNoHorizontalOverflow, attachPageGuards, pinTheme, Rig, test } from './support';

test('11: one click puts the board in French, and the server keeps the choice', async ({ page, browser }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    rig.wzdr(['card', 'create', 'A card to look at', '--priority', 'urgent', '--assignee', 'user']);
    await page.goto(rig.url());
    await expect(page.getByRole('region', { name: 'To do' })).toBeVisible();
    await assertNoHorizontalOverflow(page);

    await page.getByRole('button', { name: 'Display' }).click();
    await page.getByRole('button', { name: 'Français' }).click();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('region', { name: 'À faire' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Nouvelle carte' })).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('lang', 'fr');
    await assertNoHorizontalOverflow(page);
    await expect.poll(() => rig.wzdr(['setting', 'get', 'ui.language']).trim()).toBe('fr');

    // Another browser, in English and with nothing stored, reads the server's choice.
    const context = await browser.newContext({ locale: 'en-US' });
    await pinTheme(context);
    const other = await context.newPage();
    const otherGuards = attachPageGuards(other);
    await other.goto(rig.url());
    await expect(other.getByRole('region', { name: 'À faire' })).toBeVisible();

    await other.getByRole('button', { name: 'A card to look at' }).click();
    await expect(other.getByRole('dialog')).toContainText('Priorité');
    await assertNoHorizontalOverflow(other);
    otherGuards.assertClean();
    await context.close();

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
