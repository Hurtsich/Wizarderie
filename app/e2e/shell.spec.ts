import { expect } from '@playwright/test';
import { assertNoHorizontalOverflow, attachPageGuards, gotoWithStream, Rig, test } from './support';

interface Created {
  id: number;
}

test('t06_each_link_leads_to_its_page_and_the_stream_is_the_shells', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await page.goto(rig.url('/'));
    await expect(page.locator('[data-page="home"]')).toBeVisible();

    const nav = page.getByRole('navigation');
    for (const [name, path, marker] of [
      ['Board', '/board', '[data-page="board"]'],
      ['Projects', '/projects', '[data-page="projects"]'],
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
    const asking = rig.wzdrJson<Created>(['card', 'create', 'Asks', '--status', 'backlog']);
    const asked = rig.wzdrJson<Created>(['request', 'ask', String(asking.id), 'Fine?', '--kind', 'validation']);
    await page.goto(rig.url(`/requests/${asked.id}`));
    await expect(page.locator('[data-page="request"]')).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Fine?' })).toBeVisible();
    // A project's address with no such project: the stub's sentence, never a blank page.
    await page.goto(rig.url('/projects/nothing'));
    await expect(page.locator('[data-page="project"]')).toContainText('No such project');
    await page.goto(rig.url('/nowhere'));
    await expect(page.getByRole('heading', { name: 'Page not found' })).toBeVisible();
    await page.getByRole('link', { name: 'Back to the home page' }).click();
    await expect(page.locator('[data-page="home"]')).toBeVisible();

    // The board is visited first, so that its cards are cached; then the home page is open while a card
    // is created by the command line. The stream is the shell's: the board shows it with no reload.
    await gotoWithStream(page, rig.url());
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

test('t06b_a_cards_address_opens_its_panel_and_a_request_asked_from_the_command_line_is_counted', async ({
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

    // Nothing waits for the user yet: the link has no count.
    await gotoWithStream(page, rig.url('/'));
    const home = page.getByRole('navigation').getByRole('link', { name: /^Home/ });
    await expect(home).toHaveText('Home');
    rig.wzdr(['request', 'ask', String(card.id), 'which way?', '--kind', 'validation']);
    await expect(home).toContainText('1 thing waits for you');

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t06c_an_address_that_is_no_card_shows_the_board_and_a_sentence', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  try {
    // The server's 404 for that card is the page's own question: no guard here, it would call it a failure.
    await page.goto(rig.url('/board?card=9999'));
    await expect(page.getByRole('status')).toContainText('9999');
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();
    await expect(page.getByRole('dialog')).toHaveCount(0);
  } finally {
    await rig.stop();
  }
});

test('a_phone_has_a_header_of_one_row_and_reaches_every_page_by_finger_and_keyboard', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(rig.url('/'));
    const header = page.locator('header').first();
    await expect(header).toBeVisible();
    expect((await header.boundingBox())!.height).toBeLessThanOrEqual(64);

    const menu = page.getByRole('button', { name: /^Menu/ });
    const links = page.getByRole('navigation', { name: 'wzdr' });
    await expect(links).toBeHidden();
    // The keyboard: the button opens, Tab goes to the links, Escape folds and comes back.
    await menu.focus();
    await page.keyboard.press('Enter');
    await expect(links).toBeVisible();
    await page.keyboard.press('Tab');
    await expect(links.getByRole('link').first()).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(links).toBeHidden();
    await expect(menu).toBeFocused();

    for (const [name, marker] of [
      ['Board', '[data-page="board"]'],
      ['Settings', '[data-page="settings"]'],
      ['Docs', '[data-page="docs"]'],
    ] as const) {
      await menu.click();
      await links.getByRole('link', { name: new RegExp(`^${name}`) }).click();
      await expect(page.locator(marker)).toBeVisible();
      await expect(links).toBeHidden();
    }

    // What the header opens is as reachable by finger as the header itself.
    await page.getByRole('button', { name: 'Display' }).click();
    const choices = page.locator('header button:visible');
    for (let i = 0; i < (await choices.count()); i += 1) {
      expect((await choices.nth(i).boundingBox())!.height).toBeGreaterThanOrEqual(44);
    }
    await page.keyboard.press('Escape');
    await expect(page.getByRole('button', { name: 'Display' })).toBeFocused();

    // The chapters are folded away: the page's text is what a phone opens on.
    const chapters = page.getByRole('button', { name: 'Pages', exact: false }).first();
    await expect(chapters).toHaveAttribute('aria-expanded', 'false');
    await assertNoHorizontalOverflow(page, [390, 820, 1440]);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
