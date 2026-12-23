import { expect } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { attachPageGuards, pinTheme, Rig, test } from './support';

interface Created {
  id: number;
}

interface Listed {
  id: number;
  answer?: { choice?: string; values?: Record<string, unknown>; text?: string } | null;
  applied_by?: string | null;
}

/** The request of the plan's §7.1, as the file `--source` takes it. */
const DECISION = {
  kind: 'decision',
  text: 'Which width for the tile’s glyph?',
  form: {
    context: 'The glyph is cut at 11 mm today. Two prints came back hard to read at arm’s length.',
    options: [
      {
        id: 'keep',
        label: 'Keep 11 mm',
        implies: 'nothing changes',
        pros: ['no reprint'],
        cons: ['still hard to read'],
        recommended: false,
      },
      {
        id: 'wider',
        label: 'Go to 12 mm',
        implies: 'the twelve tiles are printed again',
        pros: ['reads at arm’s length'],
        cons: ['three hours of printing'],
        recommended: true,
      },
    ],
    why: 'The reprint is cheap and the complaint came twice.',
    fields: [{ id: 'by_when', label: 'Needed by', kind: { type: 'text' }, required: false }],
    links: [{ text: 'the two prints', url: 'https://example.org/prints' }],
  },
};

/** Asks `source` from a new card, frozen on it, by the command line. */
function ask(rig: Rig, source: unknown, title = 'Ask something'): { card: number; request: number } {
  const card = rig.wzdrJson<Created>(['card', 'create', title, '--status', 'backlog']);
  const file = path.join(rig.root, `source-${card.id}.json`);
  fs.writeFileSync(file, JSON.stringify(source));
  const request = rig.wzdrJson<Created>(['request', 'ask', String(card.id), '--source', file, '--freeze']);
  return { card: card.id, request: request.id };
}

test('t09_a_decision_is_answered_from_its_page_and_the_card_frozen_on_it_thaws', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const { card, request } = ask(rig, DECISION);
    expect(rig.wzdrJson<{ frozen: unknown }>(['card', 'show', String(card)]).frozen).not.toBeNull();

    await page.goto(rig.url(`/requests/${request}`));
    await expect(page.getByRole('heading', { name: DECISION.text })).toBeVisible();
    // The recommended option first, marked in words.
    await expect(page.locator('[data-option-id]').first()).toHaveAttribute('data-option-id', 'wider');
    await expect(page.locator('[data-option-id="wider"]')).toContainText('Recommended');

    await page.getByRole('radio', { name: 'Keep 11 mm' }).check();
    await page.getByLabel('Needed by').fill('Friday');
    await page.getByRole('button', { name: 'Submit answer' }).click();

    const shown = page.locator('[data-answer-shown]');
    await expect(shown).toContainText('Keep 11 mm');
    await expect(shown).toContainText('Needed by:');
    await expect(shown).toContainText('Friday');
    await expect(page.locator('[data-answer-form]')).toHaveCount(0);

    const listed = rig.wzdrJson<Listed[]>(['request', 'list']).find((r) => r.id === request);
    expect(listed?.answer?.choice).toBe('keep');
    expect(listed?.answer?.values).toEqual({ by_when: 'Friday' });
    expect(rig.wzdrJson<{ frozen: unknown }>(['card', 'show', String(card)]).frozen).toBeNull();

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t10_a_trial_answered_failed_needs_words_in_the_page', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const { request } = ask(rig, {
      kind: 'trial',
      text: 'Does the lid close?',
      form: { steps: ['Print the lid', 'Close it'] },
    });
    await page.goto(rig.url(`/requests/${request}`));
    await expect(page.getByRole('heading', { name: 'Does the lid close?' })).toBeVisible();
    await expect(page.locator('ol li')).toHaveCount(2);

    await page.getByRole('radio', { name: 'It failed' }).check();
    const send = page.getByRole('button', { name: 'Submit answer' });
    await expect(send).toBeDisabled();
    await expect(page.locator('[data-problems]')).toContainText('Say what you saw');

    await page.getByLabel('Your words').fill('It jams at the hinge');
    await expect(send).toBeEnabled();
    await send.click();
    await expect(page.locator('[data-answer-shown]')).toContainText('It failed');
    await expect(page.locator('[data-answer-shown]')).toContainText('It jams at the hinge');

    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t11_the_lead_sees_no_form_and_marks_the_answer_applied', async ({ page, browser }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  const context = await browser.newContext({ locale: 'en-US' });
  try {
    await pinTheme(context);
    const { request } = ask(rig, DECISION);
    rig.wzdr(['request', 'answer', String(request), '--choice', 'wider']);

    const lead = fs.readFileSync(path.join(rig.home, 'lead.token'), 'utf8').trim();
    const leadPage = await context.newPage();
    const leadGuards = attachPageGuards(leadPage);
    await leadPage.goto(`${rig.url(`/requests/${request}`, false)}#token=${lead}`);
    await expect(leadPage.locator('[data-answer-shown]')).toContainText('Go to 12 mm');
    await expect(leadPage.locator('[data-answer-form]')).toHaveCount(0);
    await expect(leadPage.getByRole('radio')).toHaveCount(0);

    await leadPage.getByLabel(/What was done/).fill('reprinted the twelve tiles');
    await leadPage.getByRole('button', { name: 'Mark applied' }).click();
    await expect(leadPage.locator('[data-applied="true"]')).toContainText('Applied by you');
    await expect(leadPage.locator('[data-applied="true"]')).toContainText('reprinted the twelve tiles');

    // The user's own page says the same, by whom.
    await page.goto(rig.url(`/requests/${request}`));
    await expect(page.locator('[data-applied="true"]')).toContainText('Applied by the lead');

    const listed = rig.wzdrJson<Listed[]>(['request', 'list']).find((r) => r.id === request);
    expect(listed?.applied_by).toBe('lead');
    guards.assertClean();
    leadGuards.assertClean();
  } finally {
    await context.close();
    await rig.stop();
  }
});

test('t12_at_390_px_a_long_word_in_the_context_does_not_scroll_the_page_sideways', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const long = 'x'.repeat(200);
    const { request } = ask(rig, {
      ...DECISION,
      form: {
        ...DECISION.form,
        context: `A ${long} word, and an address https://example.org/${long}`,
        links: [{ text: long, url: `https://example.org/${long}` }],
      },
    });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(rig.url(`/requests/${request}`));
    await expect(page.getByRole('heading', { name: DECISION.text })).toBeVisible();
    await expect(page.locator('[data-answer-form]')).toBeVisible();
    const dims = await page.evaluate(() => ({
      scroll: document.documentElement.scrollWidth,
      client: document.documentElement.clientWidth,
    }));
    expect(dims.scroll).toBeLessThanOrEqual(dims.client);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
