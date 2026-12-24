import { expect, type Page } from '@playwright/test';
import fs from 'node:fs';
import { gotoWithStream, Rig, test } from './support';

interface CreatedCard {
  id: number;
}

test('t09_sixty_reloads_in_one_tab_never_wait_for_a_connection', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true });
  try {
    await gotoWithStream(page, rig.url('/board'));
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();

    // A navigation that had to wait for a connection (HTTP/1.1 gives a browser six, per origin)
    // asks for its document late: `requestStart` is the moment the browser sent the request. The
    // stall this fixes sat there for 30 s.
    const waited: number[] = [];
    const took: number[] = [];
    const report = () =>
      console.log(
        `sixty reloads: slowest ${Math.round(Math.max(...took))} ms at load ${fs.readFileSync('/proc/loadavg', 'utf8').split(' ')[0]}`,
      );
    for (let i = 0; i < 60; i++) {
      await page.reload({ waitUntil: 'domcontentloaded' });
      await page.waitForSelector('[data-column="backlog"]', { timeout: 10_000 });
      const entry = await page.evaluate(() => {
        const navigation = performance.getEntriesByType(
          'navigation',
        )[0] as PerformanceNavigationTiming | undefined;
        return new Promise<{ requestStart: number; took: number }>((resolve) =>
          requestAnimationFrame(() =>
            resolve({
              requestStart: navigation?.requestStart ?? Number.NaN,
              took: performance.now(),
            }),
          ),
        );
      });
      took.push(entry.took);
      if (!(entry.requestStart < 1_000)) waited.push(entry.requestStart);
    }
    expect(waited, 'reloads that waited a second or more for a connection').toEqual([]);
    report();
    expect(Math.max(...took), 'the slowest reload').toBeLessThan(5_000);
  } finally {
    await rig.stop();
  }
});

test('t09b_seven_tabs_share_one_stream_and_each_one_follows_the_journal', async ({
  context,
  page,
}) => {
  const rig = await Rig.create({ withProject: true });
  const streams: string[] = [];
  const holders = new Set<Page>();
  const watch = (tab: Page) => {
    tab.on('request', (request) => {
      if (request.url().includes('/api/stream')) holders.add(tab);
    });
  };
  context.on('request', (request) => {
    if (request.url().includes('/api/stream')) streams.push(request.url());
  });
  try {
    watch(page);
    const tabs = [page];
    await gotoWithStream(page, rig.url('/board'));
    for (let i = 0; i < 6; i++) {
      const tab = await context.newPage();
      watch(tab);
      await gotoWithStream(tab, rig.url('/board'));
      await expect(tab.locator('[data-column="backlog"]')).toBeVisible();
      tabs.push(tab);
    }
    // One connection for the seven tabs of the browser — not seven.
    expect(streams.length).toBe(1);
    expect([...holders].length).toBe(1);
    const leader = [...holders][0];

    const card = rig.wzdrJson<CreatedCard>([
      'card',
      'create',
      'Seven tabs live',
      '--status',
      'backlog',
    ]);
    for (const tab of tabs) {
      await expect(
        tab.locator(`[data-column="backlog"] [data-card-id="${card.id}"]`),
      ).toBeVisible({ timeout: 15_000 });
    }

    // The tab that held the stream closes: another takes it over, and every tab still follows.
    const others = tabs.filter((tab) => tab !== leader);
    await leader.close();
    const next = rig.wzdrJson<CreatedCard>([
      'card',
      'create',
      'After the leader left',
      '--status',
      'backlog',
    ]);
    for (const tab of others) {
      await expect(
        tab.locator(`[data-column="backlog"] [data-card-id="${next.id}"]`),
      ).toBeVisible({ timeout: 15_000 });
    }
    expect(streams.length).toBe(2);
  } finally {
    await rig.stop();
  }
});
