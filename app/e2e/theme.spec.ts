import { expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { painted } from '../src/theme/cycle';
import { palette } from '../src/theme/colour';
import { attachPageGuards, Rig, test } from './support';

const TOKENS = fs.readFileSync(path.resolve(import.meta.dirname, '../src/styles/tokens.css'), 'utf8');

// The sun's hours without a place are 07:00 and 19:00 local time: the browser's zone is pinned.
test.use({ timezoneId: 'UTC' });

/** `#rrggbb` as the browser prints a computed colour. */
const rgb = (hex: string) =>
  `rgb(${[1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(', ')})`;

const bodyBackground = (page: import('@playwright/test').Page) =>
  page.evaluate(() => getComputedStyle(document.body).backgroundColor);

test('10: a quarter of an hour round a sunset the backgrounds are painted at half the tint', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const at = async (iso: string) => {
      await page.addInitScript((value) => {
        window.localStorage.setItem('wzdr.theme', 'auto');
        // The first page only: a later clock written by the spec survives a reload.
        if (window.sessionStorage.getItem('spec.clock') === null) {
          window.sessionStorage.setItem('spec.clock', '1');
          window.localStorage.setItem('wzdr.clock', value);
        }
      }, iso);
      await page.goto(rig.url());
      await expect(page.getByRole('link', { name: 'Board' })).toBeVisible();
    };

    await at('2026-06-21T18:45:00Z');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    expect(await bodyBackground(page)).toBe(rgb(painted(palette(TOKENS, 'light').bg, 'light', 0.5)));

    // Fifteen minutes after: the clock moves, the page is read again.
    await page.evaluate(() => window.localStorage.setItem('wzdr.clock', '2026-06-21T19:15:00Z'));
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    expect(await bodyBackground(page)).toBe(rgb(painted(palette(TOKENS, 'dark').bg, 'dark', 0.5)));

    // Noon: no inline variable.
    await page.evaluate(() => window.localStorage.setItem('wzdr.clock', '2026-06-21T12:00:00Z'));
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    expect(await page.evaluate(() => document.documentElement.getAttribute('style') ?? '')).not.toContain('--wz-');
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('11: dark forced at noon is kept by a reload and is the first paint', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await page.addInitScript(() => {
      window.localStorage.setItem('wzdr.clock', '2026-06-21T12:00:00Z');
      document.addEventListener('DOMContentLoaded', () => {
        (window as unknown as { __firstBackground: string }).__firstBackground = getComputedStyle(
          document.body,
        ).backgroundColor;
      });
    });
    await page.goto(rig.url());
    await page.getByRole('button', { name: 'Display' }).click();
    await page.getByRole('button', { name: 'Dark' }).click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await expect.poll(() => rig.wzdr(['setting', 'get', 'ui.theme']).trim()).toBe('dark');

    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    const first = await page.evaluate(
      () => (window as unknown as { __firstBackground: string }).__firstBackground,
    );
    expect(first).toBe(rgb(palette(TOKENS, 'dark').bg));
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('12: a suite that sets nothing is pinned to light, whatever the hour', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await page.addInitScript(() => window.localStorage.setItem('wzdr.clock', '2026-06-21T22:00:00Z'));
    await page.goto(rig.url());
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
