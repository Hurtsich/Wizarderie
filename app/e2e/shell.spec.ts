import { expect } from '@playwright/test';
import { attachPageGuards, Rig, test } from './support';

interface Created {
  id: number;
}

test('12: each link leads to its page, and the stream is the shell\'s', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await page.goto(rig.url('/'));
    await expect(page.locator('[data-page="home"]')).toBeVisible();

    const nav = page.getByRole('navigation');
    for (const [name, path, marker] of [
      ['Board', '/board', '[data-page="board"]'],
      ['Mine', '/mine', '[data-page="mine"]'],
      ['Deliverables', '/deliverables', '[data-page="deliverables"]'],
      ['Lead', '/lead', 'main:has(h2)'],
      ['Home', '/', '[data-page="home"]'],
    ] as const) {
      await nav.getByRole('link', { name: new RegExp(`^${name}`) }).click();
      await expect(page).toHaveURL(new RegExp(`${path === '/' ? '/$' : path}$`));
      await expect(page.locator(marker)).toBeVisible();
    }

    // A request's address, and one that is nothing.
    await page.goto(rig.url('/requests/1'));
    await expect(page.locator('[data-page="request"]')).toBeVisible();
    await page.goto(rig.url('/nowhere'));
    await expect(page.locator('[data-page="home"]')).toBeVisible();

    // The board is visited first, so that its cards are cached; then the home page is open while a card
    // is created by the command line. The stream is the shell's: the board shows it with no reload.
    await page.goto(rig.url());
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();
    await nav.getByRole('link', { name: /^Home/ }).click();
    await expect(page.locator('[data-page="home"]')).toBeVisible();
    const card = rig.wzdrJson<Created>(['card', 'create', 'Made while away', '--status', 'backlog']);
    await nav.getByRole('link', { name: 'Board' }).click();
    await expect(
      page.locator(`[data-column="backlog"] [data-card-id="${card.id}"]`),
    ).toContainText('Made while away');

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('13: a card\'s address opens its panel, and a request asked from the command line is counted', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const card = rig.wzdrJson<Created>(['card', 'create', 'Look at me', '--status', 'backlog']);
    await page.goto(rig.url(`/board?card=${card.id}`));
    await expect(page.getByRole('dialog')).toContainText('Look at me');
    await page.getByRole('button', { name: 'Close' }).click();
    await expect(page).toHaveURL(/\/board$/);

    await page.goto(rig.url('/board?card=9999'));
    await expect(page.getByRole('status')).toContainText('9999');

    // Nothing waits for the user yet: the link has no count.
    await page.goto(rig.url('/'));
    const home = page.getByRole('navigation').getByRole('link', { name: /^Home/ });
    await expect(home).toHaveText('Home');
    rig.wzdr(['request', 'ask', String(card.id), 'which way?', '--kind', 'validation']);
    await expect(home).toContainText('1 thing waits for you');

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
