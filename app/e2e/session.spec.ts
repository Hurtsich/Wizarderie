import { expect } from '@playwright/test';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { gotoWithStream, Rig, test } from './support';

test('t10_a_code_signs_the_browser_in_with_an_HttpOnly_cookie_that_a_new_tab_uses', async ({
  page,
  context,
}) => {
  const rig = await Rig.create({ withProject: true });
  try {
    const signed = rig.wzdrJson<{ page: string; code: string }>(['open']);
    expect(JSON.stringify(signed)).not.toContain(rig.token);
    await page.goto(`${signed.page}board#code=${signed.code}`);
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();
    expect(page.url()).not.toContain('#');

    // The session is a cookie of this browser alone: HttpOnly (no script reads it), Strict,
    // host-only (no Domain) — and the tab keeps no token.
    const port = new URL(page.url()).port;
    const cookies = await context.cookies();
    const session = cookies.find((cookie) => cookie.name === `wzdr_session_${port}`);
    expect(session, JSON.stringify(cookies.map((cookie) => cookie.name))).toBeTruthy();
    expect(session?.httpOnly).toBe(true);
    expect(session?.sameSite).toBe('Strict');
    expect(session?.domain).toBe('127.0.0.1');
    expect(session?.path).toBe('/');
    expect(await page.evaluate(() => document.cookie)).toBe('');
    expect(await page.evaluate(() => JSON.stringify(window.sessionStorage))).not.toContain(
      rig.token,
    );
    expect(await page.evaluate(() => JSON.stringify(window.localStorage))).not.toContain(
      rig.token,
    );

    // A new tab of the same browser opens signed in: no code, no token in its address.
    const second = await context.newPage();
    await gotoWithStream(second, rig.url('/board', false));
    await expect(second.locator('[data-column="backlog"]')).toBeVisible();

    // A reload asks for nothing either.
    await page.reload();
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();

    // Signing out from one tab signs every tab out: the session closes on the server, its streams
    // stop, and each page lands on the sign-in screen.
    await page.goto(rig.url('/settings', false));
    await page.getByRole('button', { name: 'Sign out' }).click();
    const asking = 'Run wzdr open in a terminal: the page opens signed in.';
    await expect(page.getByText(asking)).toBeVisible();
    await expect(second.getByText(asking)).toBeVisible({ timeout: 10_000 });
    await expect(second.locator('[data-column="backlog"]')).toHaveCount(0);
    expect((await context.cookies()).some((cookie) => cookie.name === `wzdr_session_${port}`)).toBe(
      false,
    );

    // Another browser (its own cookie jar) is not signed in.
    const browser = context.browser();
    if (browser === null) throw new Error('the browser of this context is gone');
    const stranger = await browser.newContext({ locale: 'en-US' });
    const strangerPage = await stranger.newPage();
    await strangerPage.goto(rig.url('/board', false));
    await expect(strangerPage.getByText(asking)).toBeVisible();
    await stranger.close();
  } finally {
    await rig.stop();
  }
});

test('t10b_another_local_origin_holding_the_cookie_jar_reads_and_writes_nothing', async ({
  page,
  context,
}) => {
  const rig = await Rig.create({ withProject: true });
  const server = createServer((_request, response) => {
    response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
    response.end('<!doctype html><html><body>another origin</body></html>');
  });
  const cards = async (): Promise<number> => {
    const response = await fetch(rig.url('/api/cards'), {
      headers: { Authorization: `Bearer ${rig.token}` },
    });
    return ((await response.json()) as unknown[]).length;
  };
  try {
    const signed = rig.wzdrJson<{ page: string; code: string }>(['open']);
    await page.goto(`${signed.page}board#code=${signed.code}`);
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();
    const board = `http://127.0.0.1:${new URL(page.url()).port}`;
    const project = rig.wzdrJson<{ slug: string }[]>(['project', 'list'])[0]?.slug;
    expect(project).toBeTruthy();
    const before = await cards();

    // Same host, another port: the browser sends the host's cookie there, the server refuses it.
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
    const other = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
    const stranger = await context.newPage();
    await stranger.goto(other);
    const seen = await stranger.evaluate(
      async ({ boardUrl, slug }) => {
        const out: Record<string, unknown> = { cookie: document.cookie };
        const attempt = (url: string, init?: RequestInit) =>
          fetch(url, { credentials: 'include', ...init }).then(
            (response) => `status ${response.status}`,
            (error: unknown) => `refused: ${(error as Error).name}`,
          );
        out.read = await attempt(`${boardUrl}/api/cards`);
        out.write = await attempt(`${boardUrl}/api/cards`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ project: slug, title: 'from another origin' }),
        });
        // A plain request (no CORS preflight) does reach the server: it is its Origin guard, not
        // the preflight, that must refuse it — the card is counted below.
        out.plain = await fetch(`${boardUrl}/api/cards`, {
          method: 'POST',
          mode: 'no-cors',
          credentials: 'include',
          headers: { 'Content-Type': 'text/plain' },
          body: JSON.stringify({ project: slug, title: 'from another origin, plainly' }),
        }).then(
          (response) => `opaque ${response.type}`,
          (error: unknown) => `refused: ${(error as Error).name}`,
        );
        return out;
      },
      { boardUrl: board, slug: project },
    );
    // The board's cookie is no script's to read, and neither request can be read here.
    expect(seen.cookie).toBe('');
    expect(String(seen.read)).toMatch(/^refused/);
    expect(String(seen.write)).toMatch(/^refused/);
    expect(String(seen.plain)).toBe('opaque opaque');
    // Nothing was written: the server refused every one of them with its Origin guard.
    expect(await cards()).toBe(before);

    // The same write from the board's own page is accepted: the refusal above was the origin.
    const created = await page.evaluate(
      async ({ boardUrl, slug }) => {
        const response = await fetch(`${boardUrl}/api/cards`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ project: slug, title: 'from the board itself' }),
        });
        return response.status;
      },
      { boardUrl: board, slug: project },
    );
    expect(created).toBe(201);
    await stranger.close();
  } finally {
    server.close();
    await rig.stop();
  }
});
