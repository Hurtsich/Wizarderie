import { expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { assertNoHorizontalOverflow, attachPageGuards, Rig, test } from './support';

interface Created {
  id: number;
}

test('t05_a_gesture_asked_by_the_command_line_is_on_mine_and_done_thaws_the_asking_card', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const asking = rig.wzdrJson<Created>(['card', 'create', 'Needs a login', '--status', 'todo']);
    const gesture = rig.wzdrJson<Created>([
      'gesture',
      String(asking.id),
      'Log the harness in',
      '-d',
      'Run the login command in a terminal.',
      '--freeze',
    ]);

    // The gesture is on the user's board, in « to do », with its badge and the card it came from.
    await page.goto(rig.url('/mine'));
    const tile = page.locator(`[data-column="todo"] [data-card-id="${gesture.id}"]`);
    await expect(tile).toBeVisible();
    await expect(tile.locator('[data-badge="gesture"]')).toBeVisible();
    await expect(tile.locator(`[data-gesture-origin="${asking.id}"]`)).toBeVisible();
    // The asking card is not the user's: it is not on this page.
    await expect(page.locator(`[data-card-id="${asking.id}"]`)).toHaveCount(0);

    // The user does it: the gesture goes to « done ».
    const moved = page.waitForResponse(
      (res) => res.url().endsWith(`/api/cards/${gesture.id}/move`) && res.ok(),
    );
    await tile.dragTo(page.locator('[data-column="done"]'));
    await moved;
    await expect(page.locator(`[data-column="done"] [data-card-id="${gesture.id}"]`)).toBeVisible();

    // The asking card, on the board, is thawed.
    await page
      .getByRole('navigation')
      .getByRole('link', { name: /^Board/ })
      .click();
    const waiting = page.locator(`[data-card-id="${asking.id}"]`);
    await expect(waiting).toBeVisible();
    await expect(waiting.locator('[data-badge="frozen"]')).toHaveCount(0);

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t06_a_file_delivered_by_the_command_line_is_on_deliverables', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    // An empty project says so.
    await page.goto(rig.url('/deliverables'));
    await expect(page.getByText('Nothing delivered in this project yet.')).toBeVisible();

    const card = rig.wzdrJson<Created>(['card', 'create', 'Writes a guide', '--status', 'todo']);
    const worktree = path.join(rig.repo, '.worktrees', `card-${card.id}`);
    fs.mkdirSync(worktree, { recursive: true });
    const file = path.join(worktree, 'guide.md');
    fs.writeFileSync(file, 'text');
    rig.wzdr(['deliver', String(card.id), file, '--element', 'docs/guide', '--what', 'the guide']);

    await page.goto(rig.url('/deliverables'));
    const row = page.locator('[data-domain="docs"] [data-element="guide"] [data-deliverable]');
    await expect(row).toHaveCount(1);
    await expect(row).toContainText('guide.md');
    await expect(row).toContainText('the guide');
    await expect(row.getByRole('link', { name: `#${card.id}` })).toHaveAttribute(
      'href',
      `/board?card=${card.id}`,
    );

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t07_both_pages_are_clean_and_nothing_scrolls_sideways_at_390', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const asking = rig.wzdrJson<Created>(['card', 'create', 'Asks', '--status', 'todo']);
    rig.wzdr([
      'gesture',
      String(asking.id),
      'A very long title that goes on and on, with a-very-long-unbroken-word-' + 'x'.repeat(80),
      '-d',
      'Why.',
    ]);
    const worktree = path.join(rig.repo, '.worktrees', `card-${asking.id}`);
    fs.mkdirSync(worktree, { recursive: true });
    const long = 'a-file-with-a-very-long-name-' + 'y'.repeat(80) + '.md';
    fs.writeFileSync(path.join(worktree, long), 'text');
    rig.wzdr([
      'deliver',
      String(asking.id),
      path.join(worktree, long),
      '--element',
      'docs/guide',
      '--what',
      'z'.repeat(120),
    ]);

    for (const address of ['/mine', '/deliverables']) {
      await page.goto(rig.url(address));
      await expect(page.locator('main').first()).toBeVisible();
      await expect(page.locator('[data-card-id], [data-deliverable]').first()).toBeVisible();
      await assertNoHorizontalOverflow(page, [1280, 390]);
    }
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
