import { expect, type Response } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { attachPageGuards, Rig, test } from './support';

interface Created {
  id: number;
}

/** What an agent could deliver: a page that tries to run, and to act as the user. */
const HOSTILE = `<!doctype html><meta charset="utf-8"><title>preview</title>
<style>h1 { color: rgb(1, 2, 3) }</style>
<h1 id="mark">untouched</h1>
<img src="/api/whoami" onerror="document.getElementById('mark').textContent = 'ran'">
<script>
  document.getElementById('mark').textContent = 'ran';
  fetch('/api/notes', { method: 'POST', body: JSON.stringify({ text: localStorage.getItem('wzdr.proof') }) });
</script>`;

test('a_delivered_page_opens_in_a_tab_where_nothing_runs_from_the_list_and_from_its_card', async ({
  page,
  context,
}) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    const card = rig.wzdrJson<Created>(['card', 'create', 'Makes a preview', '--status', 'todo']);
    const worktree = path.join(rig.repo, '.worktrees', `card-${card.id}`);
    fs.mkdirSync(worktree, { recursive: true });
    for (const [name, text] of [
      ['preview.html', HOSTILE],
      ['logo.svg', '<svg xmlns="http://www.w3.org/2000/svg"/>'],
    ]) {
      const file = path.join(worktree, name);
      fs.writeFileSync(file, text);
      rig.wzdr(['deliver', String(card.id), file, '--element', 'docs/preview']);
    }
    const delivered = path.join(rig.home, 'projects/repo/deliverables/docs/preview/preview.html');

    await page.goto(rig.url('/deliverables'));
    for (const from of ['/deliverables', `/board?card=${card.id}`]) {
      await page.goto(rig.url(from));
      // Everything the server answers the new tab, from its first request. One the policy refuses
      // never gets there.
      const answered: string[] = [];
      const record = (response: Response) => {
        if (response.frame().page() !== page) answered.push(new URL(response.url()).pathname);
      };
      context.on('response', record);
      const popup = context.waitForEvent('page');
      await page.getByRole('button', { name: 'preview.html', exact: true }).click();
      const tab = await popup;
      await tab.waitForURL(/\/api\/deliverables\/\d+\/file\?ticket=/);
      await tab.waitForLoadState('load');
      await expect(tab.locator('#mark')).toHaveText('untouched');
      // Its own style applies: the file is shown, not merely inert.
      await expect(tab.locator('#mark')).toHaveCSS('color', 'rgb(1, 2, 3)');
      expect(tab.url()).not.toContain(rig.token);
      expect(await tab.evaluate(() => window.opener)).toBeNull();
      context.off('response', record);
      expect(answered, 'the file, and nothing the document asked for').toEqual([
        expect.stringMatching(/^\/api\/deliverables\/\d+\/file$/),
      ]);
      await tab.close();

      await page.getByRole('button', { name: 'Copy the path of preview.html' }).click();
      await expect(page.getByText('Path copied')).toBeVisible();
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(delivered);
    }

    // SVG runs scripts: it is downloaded, and the page stays.
    const download = page.waitForEvent('download');
    await page.getByRole('button', { name: 'logo.svg', exact: true }).click();
    expect((await download).suggestedFilename()).toBe('logo.svg');
    expect(new URL(page.url()).pathname).toBe('/board');

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('closing_a_card_gives_the_focus_back_to_the_tile_that_opened_it', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const card = rig.wzdrJson<Created>(['card', 'create', 'Opens and closes', '--status', 'todo']);
    await page.goto(rig.url('/board'));
    const tile = page.locator(`[data-card-id="${card.id}"] button`).first();
    for (const close of ['Escape', 'button', 'overlay']) {
      await tile.click();
      const sheet = page.getByRole('dialog');
      await expect(sheet.getByText('Opens and closes').first()).toBeVisible();
      if (close === 'Escape') await page.keyboard.press('Escape');
      else if (close === 'button') await sheet.getByRole('button', { name: /close/i }).click();
      else await page.mouse.click(10, 300);
      await expect(sheet).toHaveCount(0);
      await expect(tile, close).toBeFocused();
    }

    // The card changes column while its sheet is open: its tile is a new element.
    await tile.click();
    await expect(page.getByRole('dialog')).toBeVisible();
    rig.wzdr(['card', 'move', String(card.id), 'backlog']);
    await expect(page.locator(`[data-column="backlog"] [data-card-id="${card.id}"]`)).toBeAttached();
    await page.keyboard.press('Escape');
    await expect(tile, 'moved').toBeFocused();
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
