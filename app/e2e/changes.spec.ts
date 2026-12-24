import { expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { attachPageGuards, Rig, test } from './support';

interface CreatedCard {
  id: number;
}

/** A card given to the fake agent, which plays `script`. */
function play(rig: Rig, title: string, script: string[]): number {
  return rig.wzdrJson<CreatedCard>([
    ...['card', 'create', title, '-d', `Work.\n\nfake:\n${script.join('\n')}\n`],
    ...['--assignee', 'worker', '--reviewer', 'user', '--status', 'todo'],
  ]).id;
}

const commit = (message: string) => `git add -A && git commit -qm '${message}'`;

test('a card is validated after its changes were read, and they stay read once merged', async ({ page }) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true, verifyCmd: 'true' });
  const guards = attachPageGuards(page);
  // A script of the card's would open a dialog.
  const dialogs: string[] = [];
  page.on('dialog', (dialog) => {
    dialogs.push(dialog.message());
    void dialog.dismiss();
  });
  try {
    const hostile = '<script>alert(1)</script>';
    const card = play(rig, 'Total the cart', [
      `runs printf 'def total(cart):\\n    return sum(cart)\\n' > cart.py && ${commit('Total the cart')}`,
      `runs git mv README.md GUIDE.md && printf '\\000\\001' > logo.bin && ${commit('Move the guide')}`,
      `runs mkdir '<script>alert(1)<' && echo '${hostile}' > '${hostile}' && ${commit(hostile)}`,
      `comment Added \`total\`. ${hostile}`,
      'move review',
    ]);
    await page.goto(rig.url());
    const tile = page.locator(`[data-column="review"] [data-card-id="${card}"]`);
    await expect(tile).toBeVisible({ timeout: 15_000 });
    rig.wzdr(['card', 'review', String(card), 'approve', '-m', 'LGTM']);
    await tile.getByRole('button').click();

    const panel = page.getByRole('dialog');
    const changes = panel.locator('[data-block="changes"]');
    await expect(changes.getByRole('list', { name: 'Commits' })).toContainText('Total the cart');
    const files = changes.getByRole('list', { name: 'Changed files' });
    await expect(files.locator('[data-file="renamed"]')).toContainText('README.md → GUIDE.md');
    await expect(files.locator('[data-file="added"]').filter({ hasText: 'cart.py' })).toContainText('+2');

    await files.getByRole('button', { name: /cart\.py/ }).click();
    await expect(files.locator('[data-line="added"]').first()).toContainText('def total(cart):');
    await files.getByRole('button', { name: /logo\.bin/ }).click();
    await expect(files).toContainText('git does not compare it line by line');
    await files.getByRole('button', { name: /README\.md/ }).click();
    await expect(files).toContainText('No line changes');
    await files.getByRole('button', { name: /alert/ }).click();
    await expect(files.locator('[data-line="added"]').filter({ hasText: hostile })).toBeVisible();
    const comment = panel.locator('.wz-comment').first();
    await expect(comment.locator('code')).toHaveText('total');
    await expect(comment).toContainText(hostile);
    expect(await panel.locator('script').count()).toBe(0);
    expect(dialogs).toEqual([]);

    // Validated from where it was read; the branch goes with the merge, what it brought stays.
    await panel.getByRole('button', { name: 'Validate' }).click();
    await expect(changes).toContainText('What the merge brought to the main branch.', { timeout: 20_000 });
    await expect(changes.getByRole('list', { name: 'Commits' }).getByRole('listitem')).toHaveCount(3);
    await expect(files.locator('[data-file]')).toHaveCount(4);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('a change of 5 000 lines leaves the panel light', async ({ page }) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  const guards = attachPageGuards(page);
  try {
    const card = play(rig, 'Big change', [
      `runs seq 1 5000 > big.txt && ${commit('Count to 5000')}`,
      'move review',
    ]);
    let read = 0;
    page.on('response', (res) => {
      if (res.url().includes('/changes')) read += 1;
    });
    await page.goto(rig.url());
    const tile = page.locator(`[data-column="review"] [data-card-id="${card}"]`);
    await expect(tile).toBeVisible({ timeout: 15_000 });
    await tile.getByRole('button').click();
    const file = page.getByRole('dialog').getByRole('button', { name: /big\.txt/ });
    await expect(file).toContainText('+5000');
    // Nothing of its lines is asked before it is unfolded.
    expect(read).toBe(1);

    const nodes = () => page.evaluate(() => document.querySelectorAll('*').length);
    const before = await nodes();
    await file.click();
    const lines = page.locator('[data-line="added"]');
    await expect(lines.last()).toContainText('300');
    // A slice, not the file: 5 000 lines would be 20 000 elements.
    expect((await nodes()) - before).toBeLessThan(2_000);
    await page.getByRole('button', { name: /^Show 300 more lines/ }).click();
    await expect(lines).toHaveCount(600);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('a run at work says what it does on the tile, the panel and the home, then is read as a thread', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  const guards = attachPageGuards(page);
  try {
    // The tests of the agent last until a file `go` is in its worktree: the page is read while they run.
    const card = play(rig, 'Slow tests', [
      'says I add the **total**, then I run the tests.',
      'commit cart.py def total(cart): return sum(cart)',
      `runs printf 'test:\\n\\t@while [ ! -e go ]; do sleep 0.1; done; rm go; echo 3 passed\\n' > Makefile`,
      'runs make test',
      `runs ${commit('Test the cart')}`,
      'move review',
    ]);
    await page.goto(rig.url());
    const tile = page.locator(`[data-card-id="${card}"]`);
    await expect(tile.locator('[data-live-line]')).toHaveText('running the tests', { timeout: 15_000 });
    await tile.getByRole('button').click();
    const panel = page.getByRole('dialog');
    await expect(panel.locator('[data-live-line]')).toHaveText('running the tests');
    await panel.getByRole('button', { name: 'Show log' }).click();
    const thread = panel.locator('[data-thread]');
    await expect(thread.locator('strong')).toHaveText('total');
    const tests = thread.getByRole('button', { name: /Runs the tests/ });
    await expect(tests).toContainText('running');

    await page.goto(rig.url('/'));
    const session = page.locator('[data-block="sessions"] [data-live-line]');
    await expect(session).toHaveText('running the tests');

    fs.writeFileSync(path.join(rig.repo, '.worktrees', `card-${card}`, 'go'), '');
    await page.goto(rig.url());
    const done = page.locator(`[data-column="review"] [data-card-id="${card}"]`);
    await expect(done).toBeVisible({ timeout: 15_000 });
    await expect(done.locator('[data-live-line]')).toHaveCount(0);
    await done.getByRole('button').click();
    await panel.getByRole('button', { name: 'Show log' }).click();
    await expect(thread.locator('[data-thread-end="succeeded"]')).toBeVisible();
    // Its answer is folded under its line.
    await expect(thread.locator('pre')).toHaveCount(0);
    await tests.click();
    await expect(thread.locator('pre')).toHaveText(['$ make test', '3 passed']);
    await thread.getByRole('button', { name: 'Show the raw log' }).click();
    await expect(thread).toContainText('runs/1/log.jsonl');
    await expect(thread.locator('pre')).toContainText('3 passed');
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
