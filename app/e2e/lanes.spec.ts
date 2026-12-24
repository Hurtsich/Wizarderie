import { expect } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { assertNoHorizontalOverflow, attachPageGuards, Rig, test, WZDR_BIN } from './support';

interface CreatedCard {
  id: number;
}

function initSecondProject(rig: Rig, slug: string): string {
  const dir = path.join(rig.root, slug);
  fs.mkdirSync(dir, { recursive: true });
  const env: NodeJS.ProcessEnv = {
    PATH: '/usr/local/bin:/usr/bin:/bin',
    HOME: rig.userHome,
    LANG: 'C.UTF-8',
    WZDR_HOME: rig.home,
  };
  execFileSync('git', ['init', '-q', '-b', 'main'], { cwd: dir, env });
  execFileSync('git', ['config', 'user.name', 'Test'], { cwd: dir, env });
  execFileSync('git', ['config', 'user.email', 'test@wzdr.invalid'], { cwd: dir, env });
  fs.writeFileSync(path.join(dir, 'README.md'), `${slug}\n`);
  execFileSync('git', ['add', 'README.md'], { cwd: dir, env });
  execFileSync('git', ['commit', '-qm', 'start'], { cwd: dir, env });
  execFileSync(WZDR_BIN, ['init'], { cwd: dir, env });
  return dir;
}

test('t07: two lanes, fold persists across reload, and new card from second lane appears live', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const betaDir = initSecondProject(rig, 'zebra');
    const env: NodeJS.ProcessEnv = {
      PATH: '/usr/local/bin:/usr/bin:/bin',
      HOME: rig.userHome,
      LANG: 'C.UTF-8',
      WZDR_HOME: rig.home,
    };

    const firstCard = rig.wzdrJson<CreatedCard>([
      'card',
      'create',
      'Repo card',
      '--status',
      'backlog',
    ]);
    const secondCard = JSON.parse(
      execFileSync(
        WZDR_BIN,
        ['--json', 'card', 'create', 'Zebra card', '--status', 'todo'],
        { cwd: betaDir, env, encoding: 'utf8' },
      ),
    ) as CreatedCard;

    await page.goto(rig.url());
    await expect(page.locator('[data-component="lane"]')).toHaveCount(2);
    await expect(page.locator(`[data-lane="repo"] [data-card-id="${firstCard.id}"]`)).toBeVisible();
    await expect(page.locator(`[data-lane="zebra"] [data-card-id="${secondCard.id}"]`)).toBeVisible();

    await assertNoHorizontalOverflow(page, [1280, 390]);

    await page.getByRole('button', { name: 'Fold repo' }).click();
    await expect(page.locator('[data-lane="repo"] [data-column]')).toHaveCount(0);

    await page.reload();
    await expect(page.locator('[data-lane="repo"] [data-column]')).toHaveCount(0);
    await expect(page.locator('[data-lane="zebra"] [data-column]')).toHaveCount(5);

    await page.getByRole('button', { name: 'New card in zebra' }).click();
    await page.getByLabel('Title').fill('Created in zebra');
    await page.getByRole('button', { name: 'Keep for later' }).click();

    await expect(page.locator('[data-lane="zebra"]').getByText('Created in zebra')).toBeVisible();

    const longName = 'Wizarderie — le jeu de rôle en ligne, édition Collector avec extension complète';
    execFileSync(WZDR_BIN, ['project', 'set', 'zebra', '--name', longName], { cwd: betaDir, env });
    await page.reload();
    await expect(page.locator('[data-lane-header="zebra"]').getByText(longName)).toBeVisible();
    await assertNoHorizontalOverflow(page, [1280, 390]);

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
