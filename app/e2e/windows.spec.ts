import { expect, type Locator } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { gotoWithStream, Rig, test } from './support';

/** The focus is somewhere in this window: on it, or on what it holds. */
async function holdsTheFocus(dialog: Locator): Promise<void> {
  await expect
    .poll(() => dialog.evaluate((window) => window.contains(document.activeElement)))
    .toBe(true);
}

test('t05c_a_panel_keeps_the_focus_when_the_button_that_had_it_goes_and_escape_closes_it', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true });
  try {
    const card = rig.wzdrJson<{ id: number }>(['card', 'create', 'Edit me', '--status', 'backlog']);
    await gotoWithStream(page, rig.url('/board'));
    const title = page.locator(`[data-card-id="${card.id}"]`).getByRole('button').first();
    await title.click();
    const panel = page.getByRole('dialog');
    // « Edit » gives way to the form it opens: the focused element is gone from the page.
    const edit = panel.getByRole('button', { name: 'Edit', exact: true });
    await edit.click();
    await expect(edit).toHaveCount(0);
    await holdsTheFocus(panel);
    await page.keyboard.press('Escape');
    await expect(panel).toHaveCount(0);
    await expect(title).toBeFocused();
  } finally {
    await rig.stop();
  }
});

for (const [where, inside] of [
  ['its_title', true],
  ['the_page_behind', false],
] as const) {
  test(`t05d_a_click_on_${where}_leaves_the_focus_in_the_new_card_window_and_escape_closes_it`, async ({
    page,
  }) => {
    const rig = await Rig.create({ withProject: true });
    try {
      await gotoWithStream(page, rig.url('/board'));
      const opener = page.getByRole('button', { name: 'New card', exact: true });
      await opener.click();
      const dialog = page.getByRole('dialog');
      await expect(page.getByLabel('Title')).toBeFocused();
      if (inside) await dialog.getByRole('heading').click();
      else await page.mouse.click(5, 5);
      await expect(page.getByLabel('Title')).not.toBeFocused();
      await holdsTheFocus(dialog);
      // From there the keyboard goes on inside the window…
      await page.keyboard.press('Tab');
      await expect(dialog.getByRole('button', { name: 'Close' })).toBeFocused();
      // …and Escape still closes it, even when nothing at all has the focus.
      await page.evaluate(() => (document.activeElement as HTMLElement).blur());
      await page.keyboard.press('Escape');
      await expect(dialog).toHaveCount(0);
      await expect(opener).toBeFocused();
    } finally {
      await rig.stop();
    }
  });
}

test('t05e_escape_closes_the_window_on_top_alone_wherever_a_click_left_the_focus', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true });
  try {
    const card = rig.wzdrJson<{ id: number }>(['card', 'create', 'Ask me', '--status', 'backlog']);
    // The lead's page: the user has no gesture to ask of themselves.
    const lead = fs.readFileSync(path.join(rig.home, 'lead.token'), 'utf8').trim();
    await gotoWithStream(page, `${rig.url(`/board?card=${card.id}`, false)}#token=${lead}`);
    const ask = page.getByRole('button', { name: 'Ask the user a gesture' });
    const dialogs = page.getByRole('dialog');
    const gesture = page.getByRole('dialog', { name: 'Ask the user a gesture' });
    // On its title, then beside it: there, what is behind is the panel it was opened from.
    for (const click of [
      () => gesture.getByRole('heading').click(),
      () => page.mouse.click(5, 5),
    ]) {
      await ask.click();
      await expect(page.getByLabel('What the user does')).toBeFocused();
      await click();
      await expect(page.getByLabel('What the user does')).not.toBeFocused();
      await holdsTheFocus(gesture);
      await page.keyboard.press('Escape');
      await expect(gesture).toHaveCount(0);
      await expect(dialogs).toHaveCount(1);
      await expect(ask).toBeFocused();
    }
    await page.keyboard.press('Escape');
    await expect(dialogs).toHaveCount(0);
  } finally {
    await rig.stop();
  }
});
