// Four of the ten scenarios of the review focus of increment I2 (plan §18), as the user — and for S19 the
// lead — sees them in the page: nothing here reloads it but where the scenario says « reloads ». The ten are
// played whole, with what the page does not show — the journal, the lead's digest, the sandbox — by
// `crates/wzdr/tests/e2e_human.rs`.
import { expect, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { contrast, palette } from '../src/theme/colour';
import { MOVING, painted } from '../src/theme/cycle';
import { attachPageGuards, gotoWithStream, pinTheme, Rig, test, WZDR_BIN } from './support';

interface Card {
  id: number;
  status: string;
  review_state: string | null;
  frozen: unknown;
  gesture_for: number | null;
  merged_sha: string | null;
}

interface Asked {
  id: number;
  answer: { choice: string | null; values: Record<string, unknown>; text: string | null } | null;
  applied_by: string | null;
}

const SLOW = { timeout: 20_000 };
const TOKENS = fs.readFileSync(path.resolve(import.meta.dirname, '../src/styles/tokens.css'), 'utf8');

/** A decision with a number to fill, on one line: the fake agent's script holds it after `ask-form`. */
const DECISION = JSON.stringify({
  kind: 'decision',
  text: 'Which width for the glyph?',
  form: {
    context: 'The glyph is cut at 11 mm today.',
    options: [
      { id: 'keep', label: 'Keep 11 mm', implies: 'nothing changes', recommended: false },
      { id: 'wider', label: 'Go to 12 mm', implies: 'the tiles are printed again', recommended: true },
    ],
    why: 'The reprint is cheap and the complaint came twice.',
    fields: [{ id: 'copies', label: 'How many copies', kind: { type: 'number' }, required: true }],
  },
});

function create(rig: Rig, title: string, script: string, more: string[]): number {
  const description = `What to do.\n\nfake:\n${script}\n`;
  const args = ['card', 'create', title, '-d', description, '--assignee', 'worker', ...more];
  return rig.wzdrJson<Card>(args).id;
}

const card = (rig: Rig, id: number) => rig.wzdrJson<Card>(['card', 'show', String(id)]);

/** The card once a review role approved it and that run is over: the lead validates no card that has a run. */
async function approved(rig: Rig, id: number): Promise<void> {
  await expect.poll(() => card(rig, id).review_state, SLOW).toBe('approved');
  await expect
    .poll(() => rig.wzdrJson<unknown[]>(['runs', '--active']).length, SLOW)
    .toBe(0);
}

/** The lead's token, which `wzdr serve` writes in the rig's home beside the user's. */
const leadToken = (rig: Rig) => fs.readFileSync(path.join(rig.home, 'lead.token'), 'utf8').trim();

/** A page of the same board opened with the lead's token. */
async function asLead(rig: Rig, page: Page, address: string): Promise<void> {
  await gotoWithStream(page, `${rig.url(address, false)}#token=${leadToken(rig)}`);
}

/** The command line as the lead runs it: the rig's own environment, and the lead's token. */
function leadRuns(rig: Rig, args: string[]): string {
  const env = {
    PATH: '/usr/local/bin:/usr/bin:/bin',
    HOME: rig.userHome,
    LANG: 'C.UTF-8',
    WZDR_HOME: rig.home,
    WZDR_FAKE_HARNESS: '1',
    WZDR_TOKEN: leadToken(rig),
  };
  return execFileSync(WZDR_BIN, args, { cwd: rig.repo, env, encoding: 'utf8' });
}

test('S10: a decision, end to end — asked by an agent, answered in the page, to apply, then applied', async ({
  page,
}) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  const guards = attachPageGuards(page);
  try {
    await gotoWithStream(page, rig.url('/'));
    await expect(page.getByText('Nothing waits for you')).toBeVisible();

    // An agent asks, with a form, and freezes its card: the request comes on the home page, counted.
    const asker = create(rig, 'Asks the width', `ask-form ${DECISION}`, ['--reviewer', 'user', '--status', 'todo']);
    const waiting = page.locator('[data-block="requests"]');
    await expect(waiting).toContainText('Which width for the glyph?', SLOW);
    await expect(page.locator('[data-home-count="1"]')).toHaveText('1 thing waits for you');
    await expect(page.getByRole('navigation').getByRole('link', { name: /^Home/ })).toContainText('1');
    expect(card(rig, asker).frozen).not.toBeNull();
    const request = rig.wzdrJson<Asked[]>(['request', 'list', '--open'])[0].id;

    // Dispatching is paused, so that « nobody marks it applied » lasts as long as the page is read.
    rig.wzdr(['setting', 'set', 'dispatcher.paused', 'on']);

    // The user answers in the request's page: an option, and a number.
    await waiting.getByRole('link', { name: /Which width for the glyph\?/ }).click();
    await expect(page).toHaveURL(new RegExp(`/requests/${request}$`));
    await expect(page.locator('[data-option-id]').first()).toHaveAttribute('data-option-id', 'wider');
    const send = page.getByRole('button', { name: 'Submit answer' });
    await page.getByRole('radio', { name: 'Go to 12 mm' }).check();
    // The number is required: no answer goes without it.
    await expect(send).toBeDisabled();
    await page.getByLabel('How many copies').fill('12');
    await page.getByLabel('Your words').fill('On the grey filament.');
    await send.click();
    await expect(page.locator('[data-answer-shown]')).toContainText('Go to 12 mm');
    await expect(page.locator('[data-applied="false"]')).toBeVisible();

    // The answer names the option's id, and the value is a number; the card thawed at the answer.
    const answer = rig.wzdrJson<Asked[]>(['request', 'list']).find((r) => r.id === request)?.answer;
    expect(answer).toEqual({ choice: 'wider', values: { copies: 12 }, text: 'On the grey filament.' });
    expect(card(rig, asker).frozen).toBeNull();

    // Back on the home page: nothing waits, and the answer is « to apply ».
    await page.getByRole('navigation').getByRole('link', { name: /^Home/ }).click();
    await expect(page.locator('[data-home-count="0"]')).toBeVisible();
    const given = page.locator(`[data-block="answers"] [data-answer-id="${request}"]`);
    await expect(given).toContainText('to apply');

    // The agent is launched again — the fake agent plays its whole script at each launch, so the card's
    // script is changed first — acts, and marks the answer: the page follows without a reload.
    const next = `fake:\ncomment acting on the answer\napplied ${request}\ncommit glyph.txt twelve\nmove review\n`;
    rig.wzdr(['card', 'edit', String(asker), '-d', next]);
    rig.wzdr(['setting', 'set', 'dispatcher.paused', 'off']);
    await expect(given).toContainText('applied by worker-1', SLOW);
    await expect(given).not.toContainText('to apply');
    await expect(page.locator('[data-block="reviews"]')).toContainText('Asks the width', SLOW);
    expect(rig.wzdrJson<Asked[]>(['request', 'list']).find((r) => r.id === request)?.applied_by).toBe('worker-1');
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('S13: a gesture asked by an agent — on the home page and the user’s board, closed by the user alone', async ({
  page,
  browser,
}) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  const guards = attachPageGuards(page);
  const context = await browser.newContext({ locale: 'en-US' });
  try {
    await pinTheme(context);
    await gotoWithStream(page, rig.url('/'));
    await expect(page.getByText('Nothing waits for you')).toBeVisible();

    // An agent asks a gesture from its card, with a freeze: it waits for the user, counted.
    const asker = create(rig, 'Needs a cable', 'gesture Plug the cable', ['--reviewer', 'user', '--status', 'todo']);
    const block = page.locator('[data-block="gestures"]');
    await expect(block).toContainText('Plug the cable', SLOW);
    await expect(block).toContainText(`for card ${asker}`);
    await expect(page.locator('[data-home-count="1"]')).toBeVisible();
    const gesture = rig.wzdrJson<Card[]>(['board', '--mine']).find((c) => c.gesture_for === asker)?.id;
    expect(gesture).toBeDefined();
    expect(card(rig, asker).frozen).not.toBeNull();
    // Pause dispatching so that thawing `asker` does not relaunch the fake worker and re-create the gesture.
    rig.wzdr(['setting', 'set', 'dispatcher.paused', 'on']);

    // The lead opens the gesture: its panel offers neither « Validate » nor the move to « Done ».
    const leadPage = await context.newPage();
    const leadGuards = attachPageGuards(leadPage);
    await asLead(rig, leadPage, `/board?card=${gesture}`);
    const leadPanel = leadPage.getByRole('dialog');
    await expect(leadPanel.locator('[data-why-code="assignee_acts"]')).toBeVisible();
    await expect(leadPanel.getByRole('button', { name: 'Validate' })).toHaveCount(0);
    const moves = leadPanel.getByLabel('Move to').locator('option');
    await expect(moves).not.toHaveCount(0);
    await expect(moves.filter({ hasText: 'Done' })).toHaveCount(0);

    // The user does it, on their own board: the gesture goes to « done »…
    await page.getByRole('navigation').getByRole('link', { name: 'Mine' }).click();
    const tile = page.locator(`[data-column="todo"] [data-card-id="${gesture}"]`);
    await expect(tile.locator('[data-badge="gesture"]')).toBeVisible();
    await expect(tile.locator(`[data-gesture-origin="${asker}"]`)).toBeVisible();
    const moved = page.waitForResponse((res) => res.url().endsWith(`/api/cards/${gesture}/move`) && res.ok());
    await tile.dragTo(page.locator('[data-column="done"]'));
    await moved;
    await expect(page.locator(`[data-column="done"] [data-card-id="${gesture}"]`)).toBeVisible();

    // … and the asking card thaws in that very move: on the board its badge is gone, and nothing waits.
    expect(card(rig, asker).frozen).toBeNull();
    await page.getByRole('navigation').getByRole('link', { name: /^Board/ }).click();
    const asking = page.locator(`[data-card-id="${asker}"]`);
    await expect(asking).toBeVisible();
    await expect(asking.locator('[data-badge="frozen"]')).toHaveCount(0);
    await page.getByRole('navigation').getByRole('link', { name: /^Home/ }).click();
    await expect(page.locator('[data-block="gestures"]')).toHaveCount(0);
    guards.assertClean();
    leadGuards.assertClean();
  } finally {
    await context.close();
    await rig.stop();
  }
});

test.describe('S17: dusk, while the user reads', () => {
  // The sun's hours without a place are 07:00 and 19:00 local time: the browser's zone is pinned.
  test.use({ timezoneId: 'UTC' });

  /** The colours the page holds this minute, by name: what its root's style resolves each `--wz-<name>` to. */
  const colours = (page: Page, names: string[]) =>
    page.evaluate((list) => {
      const style = getComputedStyle(document.documentElement);
      return Object.fromEntries(list.map((name) => [name, style.getPropertyValue(`--wz-${name}`).trim()]));
    }, names);

  /** Moves the clock the theme reads, and has the page look at it again as it does when it is seen again. */
  const clock = (page: Page, iso: string) =>
    page.evaluate((value) => {
      window.localStorage.setItem('wzdr.clock', value);
      document.dispatchEvent(new Event('visibilitychange'));
    }, iso);

  /** The inline style of the root: where the theme writes the backgrounds it tints, and nothing else. */
  const inline = (page: Page) => page.evaluate(() => document.documentElement.getAttribute('style') ?? '');

  const TEXT_PAIRS: [string, string][] = [
    ...['text', 'text-muted'].flatMap((text) =>
      ['bg', 'surface', 'surface-muted', 'surface-hover'].map((ground): [string, string] => [text, ground]),
    ),
    ['accent', 'surface'],
    ['danger', 'surface'],
    ['text-inverse', 'accent'],
  ];
  const STATES = ['accent', 'info', 'success', 'warning', 'danger', 'neutral'];
  const NAMES = [...new Set([...TEXT_PAIRS.flat(), ...STATES, ...STATES.map((s) => `${s}-soft`), ...MOVING])];

  /** The forty steps of the hour round a sunset at 19:00, one every 90 seconds: `[instant, scheme, turn]`. */
  function steps(): [string, 'light' | 'dark', number][] {
    const sunset = Date.UTC(2026, 5, 21, 19, 0, 0);
    const list: [string, 'light' | 'dark', number][] = [];
    for (let k = 19; k >= 0; k -= 1) {
      // The last step before the flip is one second short of it: at the instant itself the page is dark.
      const before = k === 0 ? 1_000 : k * 90_000;
      list.push([new Date(sunset - before).toISOString(), 'light', 1 - before / 1_800_000]);
    }
    for (let k = 0; k < 20; k += 1) {
      list.push([new Date(sunset + k * 90_000).toISOString(), 'dark', 1 - (k * 90_000) / 1_800_000]);
    }
    return list;
  }

  test('S17: the hour is readable at each of its forty steps, flips once, and a forced mode holds', async ({
    page,
    browser,
  }) => {
    const rig = await Rig.create({ withProject: true });
    const guards = attachPageGuards(page);
    try {
      expect(TEXT_PAIRS).toHaveLength(11);
      await page.addInitScript(() => {
        // The first page only: what the scenario sets afterwards survives its reload.
        if (window.sessionStorage.getItem('spec.started') === null) {
          window.sessionStorage.setItem('spec.started', '1');
          window.localStorage.setItem('wzdr.theme', 'auto');
          window.localStorage.setItem('wzdr.clock', '2026-06-21T18:20:00Z');
        }
        const spec = window as unknown as { __fades: number; __first: string };
        spec.__fades = 0;
        // Every cross-fade the page asks for is counted.
        const fade = document.startViewTransition?.bind(document);
        if (fade) {
          document.startViewTransition = ((update: () => void) => {
            spec.__fades += 1;
            return fade(update);
          }) as typeof document.startViewTransition;
        }
        document.addEventListener('DOMContentLoaded', () => {
          spec.__first = getComputedStyle(document.body).backgroundColor;
        });
      });
      const fades = () => page.evaluate(() => (window as unknown as { __fades: number }).__fades);
      const html = page.locator('html');

      // The user reads the home page, forty minutes before sunset: the light theme, nothing tinted.
      await page.goto(rig.url('/'));
      await expect(page.getByText('Nothing waits for you')).toBeVisible();
      await expect(html).toHaveAttribute('data-theme', 'light');
      expect(await inline(page)).not.toContain('--wz-');

      // The clock passes the sunset with the page open. At each step: the scheme, every background painted
      // as the cycle says, and every text pair — a state's word on its soft fill included — at 4.5:1.
      let lowest = Infinity;
      const worn: (string | null)[] = [];
      for (const [instant, scheme, turn] of steps()) {
        await clock(page, instant);
        await expect(html, instant).toHaveAttribute('data-theme', scheme);
        worn.push(await html.getAttribute('data-theme'));
        const base = palette(TOKENS, scheme);
        const held = await colours(page, NAMES);
        for (const name of MOVING) {
          expect(held[name], `${name} at ${instant}`).toBe(painted(base[name], scheme, turn));
        }
        const pairs = [...TEXT_PAIRS, ...STATES.map((s): [string, string] => [s, `${s}-soft`])];
        for (const [fore, back] of pairs) {
          const ratio = contrast(held[fore], held[back]);
          lowest = Math.min(lowest, ratio);
          expect(ratio, `${fore} on ${back} at ${instant} (${scheme}, turn ${turn})`).toBeGreaterThanOrEqual(4.5);
        }
      }
      expect(lowest).toBeLessThan(21);
      // One flip in the whole hour, in one cross-fade; then the backgrounds are back where the theme has them.
      expect(worn).toHaveLength(40);
      expect(worn.filter((scheme, i) => i > 0 && worn[i - 1] !== scheme)).toEqual(['dark']);
      expect(await fades()).toBe(1);
      await clock(page, '2026-06-21T19:31:00Z');
      await expect(html).toHaveAttribute('data-theme', 'dark');
      await expect.poll(() => inline(page)).not.toContain('--wz-');

      // The user forces dark at noon, and reloads: dark is the first paint, no light flash.
      await clock(page, '2026-06-21T12:00:00Z');
      await expect(html).toHaveAttribute('data-theme', 'light');
      // (The clock went back to noon: a change of scheme by the clock, faded like the sunset's.)
      const faded = await fades();
      expect(faded).toBe(2);
      await page.getByRole('button', { name: 'Display' }).click();
      await page.getByRole('button', { name: 'Dark' }).click();
      await expect(html).toHaveAttribute('data-theme', 'dark');
      // A choice of the user is never faded.
      expect(await fades()).toBe(faded);
      await expect.poll(() => rig.wzdr(['setting', 'get', 'ui.theme']).trim()).toBe('dark');
      await page.reload();
      await expect(html).toHaveAttribute('data-theme', 'dark');
      const first = await page.evaluate(() => (window as unknown as { __first: string }).__first);
      const [r, g, b] = [1, 3, 5].map((i) => parseInt(palette(TOKENS, 'dark').bg.slice(i, i + 2), 16));
      expect(first).toBe(`rgb(${r}, ${g}, ${b})`);
      expect(await fades()).toBe(0);

      // Reduced motion, and the clock again: the theme flips at the sunset all the same, with no fade.
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await page.getByRole('button', { name: 'Display' }).click();
      await page.getByRole('button', { name: 'Auto', exact: true }).click();
      await expect(html).toHaveAttribute('data-theme', 'light');
      await clock(page, '2026-06-21T18:59:00Z');
      await expect(html).toHaveAttribute('data-theme', 'light');
      await clock(page, '2026-06-21T19:01:00Z');
      await expect(html).toHaveAttribute('data-theme', 'dark');
      expect(await fades()).toBe(0);
      guards.assertClean();
    } finally {
      await rig.stop();
    }

    // A browser suite runs at 19:00, on a board where nobody chose a theme: it sees the light theme.
    const fresh = await Rig.create({ withProject: true });
    const context = await browser.newContext({ locale: 'en-US', timezoneId: 'UTC' });
    try {
      await pinTheme(context);
      const suite = await context.newPage();
      const suiteGuards = attachPageGuards(suite);
      await suite.addInitScript(() => window.localStorage.setItem('wzdr.clock', '2026-06-21T19:00:00Z'));
      await suite.goto(fresh.url('/'));
      await expect(suite.getByText('Nothing waits for you')).toBeVisible();
      await expect(suite.locator('html')).toHaveAttribute('data-theme', 'light');
      expect(await inline(suite)).not.toContain('--wz-');
      suiteGuards.assertClean();
    } finally {
      await context.close();
      await fresh.stop();
    }
  });
});

test('S19: a card only the user can validate — the lead’s panel offers what the reason says, and follows a setting', async ({
  page,
  browser,
}) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  const guards = attachPageGuards(page);
  const context = await browser.newContext({ locale: 'en-US' });
  // Nothing below is a gesture of the user's page: its home follows at the end of a window (10 s).
  const HELD = { timeout: 20_000 };
  test.setTimeout(150_000);
  try {
    await pinTheme(context);
    rig.wzdr(['role', 'set', 'qc', '--harness', 'fake']);
    const script = (file: string) => `commit ${file}.txt the work\nmove review\nreview approve read and run`;

    // Three approved cards: one by a review role, one by the lead itself, one the lead worked on.
    const byRole = create(rig, 'Approved by a role', script('a'), ['--reviewer', 'qc', '--status', 'todo']);
    const byLead = create(rig, 'Approved by the lead', script('b'), ['--reviewer', 'lead', '--status', 'todo']);
    const ofLead = rig.wzdrJson<Card>([
      'card',
      'create',
      'Worked on by the lead',
      '-d',
      'fake:\nreview approve read and run\n',
      '--assignee',
      'lead',
      '--reviewer',
      'qc',
      '--status',
      'todo',
    ]).id;
    leadRuns(rig, ['card', 'take', String(ofLead)]);
    leadRuns(rig, ['card', 'move', String(ofLead), 'review']);
    await approved(rig, byRole);
    await expect.poll(() => card(rig, byLead).status, SLOW).toBe('review');
    await expect.poll(() => rig.wzdrJson<unknown[]>(['runs', '--active']).length, SLOW).toBe(0);
    leadRuns(rig, ['card', 'review', String(byLead), 'approve', '-m', 'read']);
    await approved(rig, ofLead);

    // With a lead session present, the third is the lead's to validate, apart from what the user owes.
    const session = await fetch(rig.url('/api/lead/session', false), {
      method: 'POST',
      headers: { authorization: `Bearer ${leadToken(rig)}`, 'content-type': 'application/json' },
      body: JSON.stringify({ harness: 'fake', session: 's19' }),
    });
    expect(session.ok).toBe(true);

    // The user's home page: two cards to validate, counted; the third apart, the lead's.
    await gotoWithStream(page, rig.url('/'));
    const mine = page.locator('[data-block="validations"]');
    await expect(mine).toContainText('Approved by the lead');
    await expect(mine).toContainText('Worked on by the lead');
    await expect(mine).not.toContainText('Approved by a role');
    await expect(page.locator('[data-block="lead-validates"]')).toContainText('Approved by a role');
    await expect(page.locator('[data-home-count="2"]')).toHaveText('2 things wait for you');

    // The lead opens the panel of each.
    const leadPage = await context.newPage();
    const leadGuards = attachPageGuards(leadPage);
    const panel = leadPage.getByRole('dialog');
    const reason = panel.locator('[data-why-code="awaiting_validation"]');
    const validate = panel.getByRole('button', { name: 'Validate' });
    const toDone = panel.getByLabel('Move to').locator('option').filter({ hasText: 'Done' });

    // The two that are the user's: the reason says « the user », and the panel offers the lead neither the
    // button nor the move to « done ».
    for (const id of [byLead, ofLead]) {
      await asLead(rig, leadPage, `/board?card=${id}`);
      await expect(reason).toContainText('waits to be validated by the user.');
      await expect(reason).not.toContainText('or the lead');
      await expect(panel.getByLabel('Move to')).toBeVisible();
      await expect(validate).toHaveCount(0);
      await expect(toDone).toHaveCount(0);
    }
    // The one that is the lead's: the reason says so, and the panel offers both.
    await asLead(rig, leadPage, `/board?card=${byRole}`);
    await expect(reason).toContainText('waits to be validated by the user or the lead.');
    await expect(validate).toBeVisible();
    await expect(toDone).toHaveCount(1);

    // The user turns `delegation` off: the three are counted, and the button leaves the lead's open panel;
    // on again, one leaves the count and the button is back. Neither page is reloaded.
    rig.wzdr(['setting', 'set', 'delegation', 'off']);
    await expect(page.locator('[data-home-count="3"]')).toBeVisible(HELD);
    await expect(mine).toContainText('Approved by a role', HELD);
    await expect(validate).toHaveCount(0);
    await expect(toDone).toHaveCount(0);
    await expect(reason).not.toContainText('or the lead');
    rig.wzdr(['setting', 'set', 'delegation', 'on']);
    // Set outside the page: the count follows when the window of the events ends.
    await expect(page.locator('[data-home-count="2"]')).toBeVisible(HELD);
    await expect(validate).toBeVisible();

    // The lead validates the one that is its own, from its panel.
    await validate.click();
    await expect.poll(() => card(rig, byRole).merged_sha, SLOW).not.toBeNull();
    await expect(page.locator('[data-block="lead-validates"]')).toHaveCount(0, HELD);

    // A fourth card, approved by a review role of its author's own harness: the lead's, and its panel open.
    const same = create(rig, 'Same harness', script('d'), ['--reviewer', 'qc', '--status', 'todo']);
    await approved(rig, same);
    await expect(page.locator('[data-block="lead-validates"]')).toContainText('Same harness', HELD);
    await expect(page.locator('[data-home-count="2"]')).toBeVisible(HELD);
    await asLead(rig, leadPage, `/board?card=${same}`);
    await expect(reason).toContainText('or the lead');
    await expect(validate).toBeVisible();

    // The user asks for another harness: the card becomes the user's at the setting's change — counted, and
    // the button leaves the lead's open panel without a reload.
    rig.wzdr(['setting', 'set', 'review.cross_harness', 'require']);
    await expect(validate).toHaveCount(0);
    await expect(toDone).toHaveCount(0);
    await expect(reason).toContainText('waits to be validated by the user.');
    await expect(page.locator('[data-home-count="3"]')).toBeVisible(HELD);
    await expect(mine).toContainText('Same harness', HELD);
    guards.assertClean();
    leadGuards.assertClean();
  } finally {
    await context.close();
    await rig.stop();
  }
});
