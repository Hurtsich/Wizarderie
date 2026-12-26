// The home page as the user sees it (plan §10, C22): everything arrives by the stream, nothing reloads.
import { expect } from '@playwright/test';
import { assertNoHorizontalOverflow, attachPageGuards, gotoWithStream, Rig, test } from './support';

interface Created {
  id: number;
}

const SLOW = { timeout: 20_000 };

test('t06_a_request_asked_by_the_command_line_appears_and_is_counted', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const card = rig.wzdrJson<Created>(['card', 'create', 'Asks', '--status', 'backlog']);
    await gotoWithStream(page, rig.url('/'));
    await expect(page.getByText('Nothing waits for you')).toBeVisible();
    const asked = rig.wzdrJson<Created>([
      'request',
      'ask',
      String(card.id),
      'which way?',
      '--kind',
      'validation',
    ]);
    const block = page.locator('[data-block="requests"]');
    await expect(block).toContainText('which way?');
    await expect(page.getByText('1 thing waits for you').first()).toBeVisible();
    await block.getByRole('link', { name: /which way\?/ }).click();
    await expect(page).toHaveURL(new RegExp(`/requests/${asked.id}$`));
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t07_a_gesture_appears_and_leaves_when_done', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const card = rig.wzdrJson<Created>(['card', 'create', 'Needs a hand', '--status', 'backlog']);
    await gotoWithStream(page, rig.url('/'));
    const gesture = rig.wzdrJson<Created>([
      'gesture',
      String(card.id),
      'Plug the cable',
      '-d',
      'By hand.',
    ]);
    const block = page.locator('[data-block="gestures"]');
    await expect(block).toContainText('Plug the cable');
    // Made outside the page, within the window the gesture opened: read when it ends.
    rig.wzdr(['card', 'move', String(gesture.id), 'done']);
    await expect(page.locator('[data-block="gestures"]')).toHaveCount(0, SLOW);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t07b_a_gesture_made_between_the_first_load_and_the_cursor_is_shown', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const card = rig.wzdrJson<Created>(['card', 'create', 'Needs a hand', '--status', 'backlog']);
    // The cursor's read is held: the home's first answer is in the page when the gesture is made, and
    // the cursor, read after it, is already past its events. The stream will not say them.
    let letCursorGo = () => {};
    const held = new Promise<void>((resolve) => (letCursorGo = resolve));
    await page.route('**/api/events?tail=1', async (route) => {
      await held;
      await route.continue();
    });
    await page.goto(rig.url('/'));
    await expect(page.getByText('Nothing waits for you')).toBeVisible();
    rig.wzdr(['gesture', String(card.id), 'Plug the cable', '-d', 'By hand.']);
    letCursorGo();
    await expect(page.locator('[data-block="gestures"]')).toContainText('Plug the cable');
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t08_a_note_typed_on_the_page_becomes_a_card_of_the_backlog', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    await page.goto(rig.url('/'));
    await page.getByLabel('New note').fill('Think about the cache');
    await page.getByLabel('New note').press('Enter');
    const note = page.locator('[data-block="notes"] [data-note-id]');
    await expect(note).toContainText('Think about the cache');
    await note.getByRole('button', { name: 'Make a card' }).click();
    await note.getByRole('button', { name: 'Create the card' }).click();
    await expect(note).toHaveCount(0);
    await page.getByRole('navigation').getByRole('link', { name: 'Board' }).click();
    await expect(page.locator('[data-column="backlog"]')).toContainText('Think about the cache');
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t09_a_card_in_todo_is_a_session_while_it_runs_and_a_bar_after', async ({ page }) => {
  const rig = await Rig.create({ withProject: true, fakeHarness: true });
  const guards = attachPageGuards(page);
  test.setTimeout(90_000);
  try {
    await gotoWithStream(page, rig.url('/'));
    // The run outlasts the window that the card's creation opens: its session is read when that ends.
    const description =
      'What to do.\n\nfake:\nsleep 14000\ncommit notes/h.txt hi\ncomment done\nmove review\n';
    rig.wzdrJson<Created>([
      'card',
      'create',
      'Runs a while',
      '-d',
      description,
      '--assignee',
      'worker',
      '--status',
      'todo',
    ]);
    await expect(page.locator('[data-block="sessions"] [data-session-run]')).toContainText(
      'Runs a while',
      SLOW,
    );
    await expect(page.locator('[data-block="logbook"] [data-bar-state]').first()).toBeVisible(SLOW);
    await expect(page.locator('[data-block="sessions"] [data-session-run]')).toHaveCount(0, SLOW);
    await expect(page.locator('[data-block="logbook"] [data-bar-state]').first()).toBeVisible();
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t10_no_error_and_no_sideways_scroll_at_both_widths', async ({ page }) => {
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const card = rig.wzdrJson<Created>([
      'card',
      'create',
      'A card with a rather long title to wrap',
      '--status',
      'backlog',
    ]);
    rig.wzdr([
      'request',
      'ask',
      String(card.id),
      'a very long question '.repeat(8),
      '--kind',
      'validation',
    ]);
    await page.goto(rig.url('/'));
    await expect(page.locator('[data-block="requests"]')).toBeVisible();
    await assertNoHorizontalOverflow(page);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t04_setup_block_shows_project_step_and_updates_after_init', async ({ page }) => {
  const rig = await Rig.create({ withProject: false });
  const guards = attachPageGuards(page);
  try {
    await gotoWithStream(page, rig.url('/'));
    const block = page.locator('[data-block="setup"]');
    await expect(block).toBeVisible();
    await expect(block).toContainText('Run wzdr setup in a terminal.');
    const projectStep = block.locator('[data-setup-step="project"]');
    await expect(projectStep).toHaveAttribute('data-setup-done', 'false');
    await expect(projectStep).toContainText('wzdr init');
    await assertNoHorizontalOverflow(page);

    rig.wzdr(['init']);
    // `project.created` on the stream invalidates `setup` without a page reload.
    await expect(
      page.locator('[data-block="setup"] [data-setup-step="project"][data-setup-done="false"]'),
    ).toHaveCount(0);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t05_setup_block_wraps_long_detail_at_390px', async ({ page }) => {
  const rig = await Rig.create({ withProject: false });
  const guards = attachPageGuards(page);
  try {
    const longDetail =
      'bubblewrap is installed but cannot start a sandbox: bwrap: No permissions to create a new namespace, likely because the kernel does not allow non-privileged user namespaces. See <https://deb.li/bubblewrap> or <file:///usr/share/doc/bubblewrap/README.Debian.gz>. (exit status: 1). Unprivileged user namespaces may be disabled on this system';
    await page.route('**/api/setup', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({
          complete: false,
          steps: [
            {
              id: 'sandbox',
              done: false,
              detail: longDetail,
              why: { code: 'sandbox', detail: longDetail },
              commands: ['wzdr doctor'],
            },
            { id: 'git', done: true, detail: 'git runs', commands: [] },
            { id: 'lead', done: true, detail: 'ok', commands: [] },
            { id: 'agents', done: true, detail: 'ok', commands: [] },
            { id: 'roles', done: true, detail: 'ok', commands: [] },
            { id: 'project', done: false, detail: 'no project yet', why: { code: 'no_project' }, commands: ['wzdr init'] },
          ],
        }),
      });
    });

    await gotoWithStream(page, rig.url('/'));
    const block = page.locator('[data-block="setup"]');
    await expect(block).toBeVisible();
    await expect(block.locator('[data-setup-step="sandbox"]')).toContainText('README.Debian.gz');
    await assertNoHorizontalOverflow(page);
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});

test('t07c_six_moves_in_a_burst_read_the_home_and_the_logbook_twice', async ({ page }) => {
  test.setTimeout(60_000);
  const rig = await Rig.create({ withProject: true });
  const guards = attachPageGuards(page);
  try {
    const cards = Array.from({ length: 6 }, (_, i) =>
      rig.wzdrJson<Created>(['card', 'create', `Card ${i}`, '--status', 'backlog']),
    );
    const reads = { home: 0, logbook: 0 };
    page.on('request', (request) => {
      const { pathname } = new URL(request.url());
      if (pathname === '/api/home') reads.home += 1;
      if (pathname === '/api/logbook') reads.logbook += 1;
    });
    await gotoWithStream(page, rig.url('/'));
    await expect(page.getByText('Nothing waits for you')).toBeVisible();
    // The page's own first reads are over once a second passes without one.
    let seen = '';
    while (seen !== JSON.stringify(reads) || reads.logbook === 0) {
      seen = JSON.stringify(reads);
      await page.waitForTimeout(1_000);
    }
    reads.home = 0;
    reads.logbook = 0;
    for (const card of cards) {
      rig.wzdr(['card', 'move', String(card.id), 'todo']);
      await page.waitForTimeout(150);
    }
    // One read at once, one when the window of §10.4 ends, and no other.
    await expect.poll(() => reads, SLOW).toEqual({ home: 2, logbook: 2 });
    await page.waitForTimeout(12_000);
    expect(reads).toEqual({ home: 2, logbook: 2 });
    guards.assertClean();
  } finally {
    await rig.stop();
  }
});
