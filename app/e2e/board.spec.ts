import { expect } from '@playwright/test';
import { assertNoHorizontalOverflow, attachPageGuards, gotoWithStream, Rig, test } from './support';

interface CreatedCard {
  id: number;
}

test('6: a card created and moved by the command line appears without a reload', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await gotoWithStream(page, rig.url());
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();

    const card = rig.wzdrJson<CreatedCard>([
      'card',
      'create',
      'CLI live card',
      '--status',
      'backlog',
    ]);

    const inBacklog = page.locator(`[data-column="backlog"] [data-card-id="${card.id}"]`);
    await expect(inBacklog).toBeVisible();
    await expect(inBacklog).toContainText('CLI live card');

    rig.wzdr(['card', 'move', String(card.id), 'todo']);

    const inTodo = page.locator(`[data-column="todo"] [data-card-id="${card.id}"]`);
    await expect(inTodo).toBeVisible();
    await expect(inBacklog).toHaveCount(0);

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('7: drag a card to todo; fake harness shows running then sits in review', async ({ page }) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  const guards = attachPageGuards(page);
  try {
    const card = rig.wzdrJson<CreatedCard>([
      'card',
      'create',
      'Fake run card',
      '-d',
      'Work.\n\nfake:\nsleep 800\ncommit notes/work.txt done by fake\ncomment finished\nmove review\n',
      '--assignee',
      'worker',
      '--reviewer',
      'user',
      '--status',
      'backlog',
    ]);

    await gotoWithStream(page, rig.url());
    const source = page.locator(`[data-column="backlog"] [data-card-id="${card.id}"]`);
    await expect(source).toBeVisible();

    await source.dragTo(page.locator('[data-column="todo"]'));

    const runningBadge = page.locator(`[data-card-id="${card.id}"] [data-badge="running"]`);
    await expect(runningBadge).toBeVisible({ timeout: 10_000 });

    const inReview = page.locator(`[data-column="review"] [data-card-id="${card.id}"]`);
    await expect(inReview).toBeVisible({ timeout: 15_000 });
    await expect(runningBadge).toHaveCount(0);

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('10: opened without a token asks for it; wrong token says so', async ({ page }) => {
  const rig = await Rig.create();
  try {
    await page.goto(rig.url('/board', false));
    await expect(page.getByText('Run wzdr open in a terminal: the page opens signed in.')).toBeVisible();

    // Ten characters are read as a code: a mistyped one is refused out loud.
    await page.getByLabel('Code or token').fill('wrong-token');
    await page.getByRole('button', { name: 'Connect' }).click();
    await expect(page.getByRole('alert')).toContainText('expired or was already used');

    await page.getByLabel('Code or token').fill('a-token-that-is-not-one');
    await page.getByRole('button', { name: 'Connect' }).click();

    await expect(page.getByText('The token was rejected. Sign in again.')).toBeVisible();

    await page.getByLabel('Code or token').fill(rig.token);
    await page.getByRole('button', { name: 'Connect' }).click();

    await expect(page.locator('[data-column="backlog"]')).toBeVisible();
  } finally {
    await rig.stop();
  }
});

test('11: board does not overflow horizontally at 1280px or 390px', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    rig.wzdrJson<CreatedCard>([
      'card',
      'create',
      'Responsive check card with a reasonably long title for narrow screens',
      '--status',
      'backlog',
    ]);

    await gotoWithStream(page, rig.url());
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();

    await assertNoHorizontalOverflow(page, [1280, 390]);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('a code of `wzdr open` signs a page in once, and no token is ever in its address', async ({ page, browser }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const signed = rig.wzdrJson<{ page: string; code: string }>(['open']);
    expect(JSON.stringify(signed)).not.toContain(rig.token);

    await page.goto(`${signed.page}board#code=${signed.code}`);
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();
    expect(page.url()).not.toContain('#');
    // The session is the browser's cookie: a reload asks for nothing.
    await page.reload();
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();
    await assertNoHorizontalOverflow(page);
    guards.assertClean();

    // The same code in another browser is spent: the page says so and asks again.
    const context = await browser.newContext({ locale: 'en-US' });
    const other = await context.newPage();
    await other.goto(`${signed.page}board#code=${signed.code}`);
    await expect(other.getByRole('alert')).toContainText('expired or was already used');

    // Typed by hand, as `wzdr open` writes it when no browser shows the page.
    const next = rig.wzdrJson<{ code: string }>(['open']).code;
    await other.getByLabel('Code or token').fill(`${next.slice(0, 5)}-${next.slice(5)}`);
    await other.getByRole('button', { name: 'Connect' }).click();
    await expect(other.locator('[data-column="backlog"]')).toBeVisible();
    await context.close();
  } finally {
    await rig.stop();
  }
});

test('t05_a_new_card_dialog_takes_the_focus_escape_closes_it_and_gives_the_focus_back', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await gotoWithStream(page, rig.url('/board'));
    const opener = page.getByRole('button', { name: 'New card', exact: true });
    await opener.click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();
    await expect(page.getByLabel('Title')).toBeFocused();

    // Tab stays inside the window and wraps at its end.
    const first = dialog.getByRole('button', { name: 'Close' });
    const last = dialog.getByRole('button', { name: 'Create and launch' });
    await last.focus();
    await page.keyboard.press('Tab');
    await expect(first).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(last).toBeFocused();

    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(opener).toBeFocused();

    // A card's panel is a window too: the focus goes into it, Escape closes it, and the focus
    // comes back to the card it was opened from.
    const card = rig.wzdrJson<{ id: number }>(['card', 'create', 'Focus me', '--status', 'backlog']);
    const tile = page.locator(`[data-column="backlog"] [data-card-id="${card.id}"]`);
    await expect(tile).toBeVisible();
    const title = tile.getByRole('button').first();
    await title.click();
    const panel = page.getByRole('dialog');
    await expect(panel).toBeVisible();
    await expect(panel).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(panel).toHaveCount(0);
    await expect(title).toBeFocused();

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
