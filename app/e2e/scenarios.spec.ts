// Two of the nine scenarios of the plan's review focus (§18), as the user sees them in the page:
// nothing here reloads it. The nine are played whole, with what the page does not show — the
// repository, the journal, the sandbox — by `crates/wzdr/tests/e2e_scenarios.rs`.
import { expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { attachPageGuards, gotoWithStream, Rig, test } from './support';

interface Card {
  id: number;
  merged_sha: string | null;
}

const SLOW = { timeout: 20_000 };

function create(rig: Rig, title: string, script: string, more: string[]): number {
  const description = `What to do.\n\nfake:\n${script}\n`;
  const args = ['card', 'create', title, '-d', description, '--assignee', 'worker', ...more];
  return rig.wzdrJson<Card>(args).id;
}

test('S1: the whole loop — a card dragged to todo is worked, reviewed, validated and merged', async ({
  page,
}) => {
  const rig = await Rig.create({
    withProject: true,
    fakeHarness: true,
    // Passes only on the card's own work.
    verifyCmd: 'test -f notes/s1.txt',
  });
  const guards = attachPageGuards(page);
  try {
    rig.wzdr(['role', 'set', 'qc', '--harness', 'fake']);
    const script =
      'sleep 800\ncommit notes/s1.txt the whole loop\ncomment what was done\nmove review\n' +
      'review approve read and run';
    const id = create(rig, 'The whole loop', script, ['--reviewer', 'qc']);
    const tile = page.locator(`[data-card-id="${id}"]`);
    const column = (name: string) => page.locator(`[data-column="${name}"] [data-card-id="${id}"]`);

    await gotoWithStream(page, rig.url());
    await expect(column('backlog')).toBeVisible();

    // Put in « to do »: an agent takes it.
    await column('backlog').dragTo(page.locator('[data-column="todo"]'));
    await expect(tile.locator('[data-badge="running"]')).toBeVisible(SLOW);

    // Handed over, then approved by the reviewer: it waits for a validation.
    await expect(column('review')).toBeVisible(SLOW);
    await expect(tile.locator('[data-badge="review-state"]')).toBeVisible(SLOW);
    await expect(tile.locator('[data-badge="running"]')).toHaveCount(0, SLOW);
    await tile.getByRole('button').click();
    const panel = page.getByRole('dialog');
    await expect(panel.locator('[data-why-code="awaiting_validation"]')).toBeVisible(SLOW);
    // The work run and the review run.
    await expect(panel.locator('[data-run-id]')).toHaveCount(2);

    // Validated: the queue merges it.
    await panel.getByRole('button', { name: 'Validate' }).click();
    await expect(column('done')).toBeVisible(SLOW);
    await expect(column('done').locator('[data-badge="merged"]')).toBeVisible(SLOW);
    await expect(panel.locator('[data-why-code="merged"]')).toBeVisible(SLOW);
    await expect(panel.locator('[data-run-id]')).toHaveCount(3);

    // What the page said is what happened: the file is on the main branch, the worktree is gone.
    expect(rig.wzdrJson<Card>(['card', 'show', String(id)]).merged_sha).not.toBeNull();
    expect(fs.readFileSync(path.join(rig.repo, 'notes/s1.txt'), 'utf8')).toBe('the whole loop\n');
    expect(fs.existsSync(path.join(rig.repo, `.worktrees/card-${id}`))).toBe(false);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('S7: a chain of freezes — a card waits for another one, merged, and for an answer', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true, verifyCmd: 'false' });
  const guards = attachPageGuards(page);
  try {
    const byHand = ['--reviewer', 'user'];
    const a = create(rig, 'A', 'commit a.txt the first\nmove review', [...byHand, '--status', 'todo']);
    const b = create(rig, 'B', 'commit b.txt the second\nmove review', byHand);
    const request = rig.wzdrJson<{ id: number }>([
      'request',
      'ask',
      String(b),
      'Which way?',
      '--kind',
      'validation',
    ]).id;
    const reason = 'after A and the answer';
    rig.wzdr([
      'card',
      'freeze',
      String(b),
      '-m',
      reason,
      '--until-card',
      String(a),
      '--until-request',
      String(request),
    ]);
    rig.wzdr(['card', 'move', String(b), 'todo']);
    const tile = (id: number) => page.locator(`[data-card-id="${id}"]`);
    const column = (name: string, id: number) =>
      page.locator(`[data-column="${name}"] [data-card-id="${id}"]`);
    const frozen = tile(b).locator('[data-badge="frozen"]');

    await gotoWithStream(page, rig.url());
    await expect(column('todo', b)).toBeVisible();
    await expect(frozen).toHaveAttribute('title', reason);

    // A is validated, and its merge fails: it comes back, and B has not moved.
    await expect(column('review', a)).toBeVisible(SLOW);
    rig.wzdr(['card', 'review', String(a), 'approve', '-m', 'fine']);
    rig.wzdr(['card', 'move', String(a), 'done']);
    await expect(tile(a).locator('[data-badge="returned"]')).toBeVisible(SLOW);
    await expect(frozen).toBeVisible();
    await expect(column('todo', b)).toBeVisible();

    // Then A merges: B still waits for the answer.
    rig.wzdr(['project', 'set', 'repo', '--verify', 'true']);
    await expect(column('review', a)).toBeVisible(SLOW);
    rig.wzdr(['card', 'review', String(a), 'approve', '-m', 'fine']);
    rig.wzdr(['card', 'move', String(a), 'done']);
    await expect(column('done', a).locator('[data-badge="merged"]')).toBeVisible(SLOW);
    await expect(frozen).toBeVisible();
    await tile(b).getByRole('button').click();
    const panel = page.getByRole('dialog');
    await expect(panel.locator('[data-panel-frozen="true"]')).toContainText(reason);
    await expect(panel.locator('[data-why-code="frozen"]')).toBeVisible();

    // The user answers in the panel: B thaws by itself, and starts.
    const asked = panel.locator(`[data-request-id="${request}"]`);
    await asked.locator('input[type="radio"][value="approved"]').check();
    await asked.locator('input[type="text"]').fill('That way');
    await asked.locator('button[type="submit"]').click();
    await expect(frozen).toHaveCount(0, SLOW);
    await expect(panel.locator('[data-panel-frozen="true"]')).toHaveCount(0);
    await expect(column('review', b)).toBeVisible(SLOW);
    await expect(panel.locator('[data-run-id]')).toHaveCount(1);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
