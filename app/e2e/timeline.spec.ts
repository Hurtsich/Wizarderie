// The time line, in a browser: a card is created, worked and handed over; the journal shows its events newest
// first; filtered on the card and on the family `run.`, only its runs' events; the address is the view.
import { expect } from '@playwright/test';
import { attachPageGuards, gotoWithStream, Rig, test } from './support';

interface Card {
  id: number;
}

const SLOW = { timeout: 20_000 };

test('the time line shows a card’s events newest first, filtered, and the address is the view', async ({
  page,
  context,
}) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true, verifyCmd: 'true' });
  const guards = attachPageGuards(page);
  try {
    const script = 'commit notes/t.txt the time line\ncomment what was done\nmove review';
    const other = rig.wzdrJson<Card>(['card', 'create', 'Other card', '-d', 'Nothing.']).id;
    const id = rig.wzdrJson<Card>([
      'card',
      'create',
      'The worked card',
      '-d',
      `What to do.\n\nfake:\n${script}\n`,
      '--assignee',
      'worker',
      '--reviewer',
      'user',
      '--status',
      'todo',
    ]).id;
    const tile = page.locator(`[data-card-id="${id}"]`);

    await gotoWithStream(page, rig.url());
    await expect(page.locator(`[data-column="review"] [data-card-id="${id}"]`)).toBeVisible(SLOW);
    await expect(tile.locator('[data-badge="running"]')).toHaveCount(0, SLOW);

    // Not `openSettingsTab`: it counts the tab once, before the page it just opened has drawn it.
    await page.getByRole('navigation').getByRole('link', { name: /^Settings/ }).click();
    await page.locator('#settings-tab-timeline').click();
    const rows = page.locator('[data-timeline] [data-event-id]');
    await expect(rows.first()).toBeVisible(SLOW);

    // Newest first: the ids only go down.
    const all = (await rows.evaluateAll((els) => els.map((e) => Number(e.getAttribute('data-event-id')))));
    expect(all.length).toBeGreaterThan(4);
    expect(all).toEqual([...all].sort((a, b) => b - a));
    // No snake_case code leaks into any event sentence in either language.
    const enTexts = await rows.evaluateAll((els) => els.map((e) => e.textContent ?? ''));
    for (const line of enTexts) {
      expect(line, 'en timeline line').not.toMatch(/\b[a-z]+_[a-z_]+\b/);
    }
    await page.getByRole('button', { name: 'Display' }).click();
    await page.getByRole('button', { name: 'Français' }).click();
    await page.keyboard.press('Escape');
    await expect(page.locator('html')).toHaveAttribute('lang', 'fr');
    const frTexts = await rows.evaluateAll((els) => els.map((e) => e.textContent ?? ''));
    // Switching language logs a setting.changed event, so the French view has at least as many rows.
    expect(frTexts.length).toBeGreaterThanOrEqual(enTexts.length);
    for (const line of frTexts) {
      expect(line, 'fr timeline line').not.toMatch(/\b[a-z]+_[a-z_]+\b/);
    }
    await page.getByRole('button', { name: 'Affichage' }).click();
    await page.getByRole('button', { name: 'English' }).click();
    await page.keyboard.press('Escape');
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    // Both cards are in the unfiltered view.
    await expect(page.locator(`[data-timeline] a[href="/board?card=${other}"]`).first()).toBeVisible();

    // Filtered on the card, then on the family of its runs.
    await page.getByLabel('Card number').fill(String(id));
    await expect(page.locator(`[data-timeline] a[href="/board?card=${other}"]`)).toHaveCount(0, SLOW);
    await page.getByLabel('Family').selectOption('run.');
    await expect(rows.first()).toBeVisible(SLOW);
    const kinds = await rows.evaluateAll((els) => els.map((e) => e.getAttribute('data-event-kind') ?? ''));
    expect(kinds.length).toBeGreaterThanOrEqual(2);
    expect(kinds.every((k) => k.startsWith('run.'))).toBe(true);
    expect(kinds).toContain('run.started');
    expect(kinds).toContain('run.ended');
    const links = await page.locator('[data-timeline] a').evaluateAll((els) => els.map((e) => e.getAttribute('href')));
    expect(links.every((h) => h === `/board?card=${id}`)).toBe(true);

    // The address copied into a new tab draws the same view.
    const address = page.url();
    expect(address).toContain(`card=${id}`);
    expect(address).toContain('kind=run.');
    const second = await context.newPage();
    const guards2 = attachPageGuards(second);
    // The token lives in a tab's own session storage: a new tab brings it in the hash, as the board's link does.
    await second.goto(`${address}#token=${rig.token}`);
    await expect(second).toHaveURL(address);
    await expect(second.locator('[data-timeline] [data-event-id]').first()).toBeVisible(SLOW);
    const again = await second
      .locator('[data-timeline] [data-event-id]')
      .evaluateAll((els) => els.map((e) => Number(e.getAttribute('data-event-id'))));
    expect(again).toEqual(await rows.evaluateAll((els) => els.map((e) => Number(e.getAttribute('data-event-id')))));
    guards2.assertClean();
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('an event written between the first page and the cursor is shown', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    rig.wzdr(['card', 'create', 'Already there', '--status', 'backlog']);
    // The shell's own stream is opened first: on a direct visit it would read everything again once its
    // cursor is known, and hide what the time line's cursor misses.
    await gotoWithStream(page, rig.url());
    let letCursorGo = () => {};
    const held = new Promise<void>((resolve) => (letCursorGo = resolve));
    await page.route('**/api/events?tail=1', async (route) => {
      await held;
      await route.continue();
    });
    await page.getByRole('navigation').getByRole('link', { name: /^Settings/ }).click();
    await page.locator('#settings-tab-timeline').click();
    await expect(page.locator('[data-timeline] [data-event-id]').first()).toBeVisible(SLOW);
    const late = rig.wzdrJson<Card>(['card', 'create', 'Written late', '--status', 'backlog']).id;
    letCursorGo();
    await expect(page.locator(`[data-timeline] a[href="/board?card=${late}"]`).first()).toBeVisible();
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
