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
    await expect(page.getByText('Enter your access token to open the board.')).toBeVisible();

    await page.getByLabel('Access token').fill('wrong-token');
    await page.getByRole('button', { name: 'Connect' }).click();

    await expect(page.getByText('The token was rejected (401). Enter a valid token.')).toBeVisible();

    await page.getByLabel('Access token').fill(rig.token);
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
