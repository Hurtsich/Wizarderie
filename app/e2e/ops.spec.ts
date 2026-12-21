import { expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { assertNoHorizontalOverflow, attachPageGuards, gotoWithStream, Rig, test } from './support';

interface Card {
  id: number;
}

const SLOW = { timeout: 20_000 };

test('t04_incidents_live_relaunch_dot_and_diagnostic_repo_check', async ({ page }) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  const guards = attachPageGuards(page);
  try {
    rig.wzdr(['role', 'set', 'qc', '--harness', 'fake']);
    rig.wzdr(['role', 'set', 'researcher', '--harness', 'fake']);
    const script =
      'comment nothing delivered\nnext\nsleep 800\ncommit notes/ok.txt ok\ncomment done\nmove review\nreview approve ok';
    const card = rig.wzdrJson<Card>([
      'card',
      'create',
      'Failing card',
      '-d',
      `What to do.\n\nfake:\n${script}\n`,
      '--assignee',
      'worker',
    ]);

    await gotoWithStream(page, rig.url('/settings/incidents'));
    await expect(page.getByTestId('incidents-empty')).toBeVisible();
    await expect(page.getByTestId('settings-incident-dot')).toHaveCount(0);

    // Move card to todo: its agent finishes without delivering, opening a run_failed incident live.
    rig.wzdr(['card', 'move', String(card.id), 'todo']);

    const incident = page.locator('[data-incident-kind="run_failed"]');
    await expect(incident).toBeVisible(SLOW);
    await expect(incident).toContainText(`wzdr card relaunch ${card.id}`);
    await expect(page.getByTestId('settings-incident-dot')).toBeVisible();
    await assertNoHorizontalOverflow(page, [1280, 390]);

    // Relaunch from the page: the incident leaves and the tab dot disappears without a reload.
    await incident.getByRole('button', { name: 'Relaunch', exact: true }).click();
    await expect(incident).toHaveCount(0, SLOW);
    await expect(page.getByTestId('settings-incident-dot')).toHaveCount(0);

    // Switch to Diagnostic: checks are listed and repo:repo passes.
    await page.locator('#settings-tab-diagnostic').click();
    await expect(page.locator('[data-settings-tab="diagnostic"]')).toBeVisible();
    await expect(page.locator('[data-check-id="server"]')).toBeVisible();
    const repoCheck = page.locator('[data-check-id="repo:repo"]');
    await expect(repoCheck).toBeVisible();
    await expect(repoCheck).toHaveAttribute('data-check-state', 'ok');
    await assertNoHorizontalOverflow(page, [1280, 390]);

    // Move the project's repository away: diagnostic marks repo:repo as failing and names it.
    const movedRepo = path.join(rig.root, 'repo-moved');
    fs.renameSync(rig.repo, movedRepo);
    await page.reload();
    await expect(repoCheck).toHaveAttribute('data-check-state', 'failing');
    await expect(repoCheck).toContainText('repo');
    await expect(page.getByTestId('diagnostic-summary')).toBeVisible();

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
