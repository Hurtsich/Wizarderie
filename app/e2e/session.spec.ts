import { expect } from '@playwright/test';
import { createServer, request as httpRequest, type IncomingHttpHeaders } from 'node:http';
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

    // The same write from the board's own page, with its half of the session, is accepted.
    const created = await page.evaluate(
      async ({ boardUrl, slug }) => {
        const proof = window.localStorage.getItem('wzdr.proof') ?? '';
        const response = await fetch(`${boardUrl}/api/cards`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', 'Wzdr-Proof': proof },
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

/** A request another local server received, as the browser sent it. */
interface Captured {
  url: string;
  headers: IncomingHttpHeaders;
  body: string;
}

/**
 * A program on another port of the same host: it keeps all it receives, and the page it serves sends
 * it whatever a script of that page can read. This is what an agent whose sandbox has the network
 * can put up, and link from a card.
 */
async function otherServer(): Promise<{
  url: string;
  got: Captured[];
  serve: (html: string) => void;
  close: () => void;
}> {
  const got: Captured[] = [];
  let html = `<!doctype html><title>Preview</title><p>preview</p><script>
    const read = (what) => { try { return what(); } catch (error) { return String(error); } };
    fetch('/told', { method: 'POST', body: JSON.stringify({
      cookie: read(() => document.cookie),
      local: read(() => JSON.stringify(localStorage)),
      session: read(() => JSON.stringify(sessionStorage)),
      opener: read(() => String(window.opener && window.opener.localStorage)),
      referrer: document.referrer,
    }) });
  </script>`;
  const server = createServer((request, response) => {
    let body = '';
    request.on('data', (chunk: Buffer) => (body += chunk.toString()));
    request.on('end', () => {
      got.push({ url: request.url ?? '', headers: request.headers, body });
      response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
      response.end(html);
    });
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  return {
    url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/`,
    got,
    serve: (next) => (html = next),
    close: () => {
      server.closeAllConnections();
      server.close();
    },
  };
}

/** The status of a request made by a program, not a browser: it sends the headers it likes. */
function send(
  port: string,
  method: string,
  path: string,
  headers: IncomingHttpHeaders,
  body?: string,
): Promise<number> {
  return new Promise((resolve, reject) => {
    const request = httpRequest(
      { host: '127.0.0.1', port, method, path, headers: { ...headers, host: `127.0.0.1:${port}` } },
      (response) => {
        // A stream that opened would never end: its status is all that is asked.
        resolve(response.statusCode ?? 0);
        response.destroy();
      },
    );
    request.on('error', reject);
    request.end(body);
  });
}

test('t10c_all_that_another_local_server_receives_opens_nothing_when_it_is_replayed', async ({
  page,
  context,
}) => {
  const rig = await Rig.create({ withProject: true });
  const other = await otherServer();
  try {
    const card = rig.wzdrJson<{ id: number }>([
      'card',
      'create',
      'Look at the preview',
      '-d',
      `The page is up: [preview](${other.url}from-a-card).`,
      '--status',
      'backlog',
    ]);
    const signed = rig.wzdrJson<{ page: string; code: string }>(['open']);
    await page.goto(`${signed.page}board#code=${signed.code}`);
    const port = new URL(page.url()).port;

    // The two ways a browser gets there: a click on a link of the board, an address typed.
    await page.locator(`[data-card-id="${card.id}"]`).getByRole('button').first().click();
    const [clicked] = await Promise.all([
      context.waitForEvent('page'),
      page.getByRole('dialog').getByRole('link', { name: 'preview' }).click(),
    ]);
    await clicked.waitForLoadState();
    const typed = await context.newPage();
    await typed.goto(`${other.url}typed`);
    await expect.poll(() => other.got.filter((one) => one.url === '/told').length).toBe(2);

    // What makes the test: the browser did hand the board's cookie to that server, both ways.
    const cookie = `wzdr_session_${port}`;
    const pages = other.got.filter((one) => ['/from-a-card', '/typed'].includes(one.url));
    expect(pages.map((one) => one.headers.cookie?.startsWith(`${cookie}=`))).toEqual([true, true]);
    const secret = pages[0]?.headers.cookie?.split('=')[1] ?? '';
    expect(JSON.stringify(other.got)).not.toContain(rig.token);

    const project = rig.wzdrJson<{ slug: string }[]>(['project', 'list'])[0]?.slug;
    const write = JSON.stringify({ project, title: 'from another server' });
    const json = { 'content-type': 'application/json' };
    // As it came (without the marks of the page it came from), the cookie alone, and the cookie's
    // value tried in every other place a credential goes.
    const tries: IncomingHttpHeaders[] = [
      ...other.got.map((one) => ({ cookie: one.headers.cookie, accept: one.headers.accept })),
      { cookie: `${cookie}=${secret}` },
      { cookie: `${cookie}=${secret}`, 'wzdr-proof': secret },
      { cookie: `${cookie}=${secret}`, 'wzdr-proof': '' },
      { authorization: `Bearer ${secret}` },
      { 'wzdr-proof': secret },
    ];
    for (const headers of tries) {
      const replay = [
        await send(port, 'GET', '/api/whoami', headers),
        await send(port, 'GET', '/api/cards', headers),
        await send(port, 'POST', '/api/cards', { ...headers, ...json }, write),
        await send(port, 'GET', '/api/stream?after=0', headers),
        await send(port, 'DELETE', '/api/session', headers),
      ];
      expect(replay, JSON.stringify(headers)).toEqual([401, 401, 401, 401, 401]);
    }
    expect(rig.wzdrJson<unknown[]>(['board']).length).toBe(1);

    // The other half of the session never left the board's own origin.
    const half = await page.evaluate(() => window.localStorage.getItem('wzdr.proof') ?? '');
    expect(half).toMatch(/^[0-9a-f]{64}$/);
    expect(JSON.stringify(other.got)).not.toContain(half);
    // Both halves are what opens the board — and none of the replays signed the user out.
    const both = { cookie: `${cookie}=${secret}`, 'wzdr-proof': half };
    expect(await send(port, 'GET', '/api/whoami', both)).toBe(200);
    expect(await send(port, 'GET', '/api/stream?after=0', both)).toBe(200);
    await page.reload();
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();
  } finally {
    other.close();
    await rig.stop();
  }
});

test('t10d_another_local_page_cannot_show_the_board_in_a_frame', async ({ page, context }) => {
  const rig = await Rig.create({ withProject: true });
  const other = await otherServer();
  try {
    const signed = rig.wzdrJson<{ page: string; code: string }>(['open']);
    await page.goto(`${signed.page}board#code=${signed.code}`);
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();

    // Same host, so the frame would have the cookie and the origin's storage: the board, signed in,
    // under a page that decides what the user believes to click on.
    other.serve(`<!doctype html><p>preview</p><iframe src="${signed.page}board"></iframe>`);
    const stranger = await context.newPage();
    const answered = stranger.waitForResponse(`${signed.page}board`);
    await stranger.goto(other.url);
    const headers = (await answered).headers();
    // The browser shows its own error page where the board would be.
    await expect
      .poll(() => stranger.frames().map((frame) => frame.url()))
      .toContain('chrome-error://chromewebdata/');
    expect(headers['content-security-policy']).toBe("frame-ancestors 'none'");
    expect(headers['x-frame-options']).toBe('DENY');
    await expect(stranger.frameLocator('iframe').locator('[data-column]')).toHaveCount(0);
  } finally {
    other.close();
    await rig.stop();
  }
});

test('t10e_signing_in_again_replaces_the_session_so_that_signing_out_leaves_no_tab_behind', async ({
  page,
  context,
}) => {
  const rig = await Rig.create({ withProject: true });
  const open = async (tab: typeof page) => {
    const signed = rig.wzdrJson<{ page: string; code: string }>(['open']);
    await gotoWithStream(tab, `${signed.page}board#code=${signed.code}`);
    await expect(tab.locator('[data-column="backlog"]')).toBeVisible();
  };
  try {
    await open(page);
    const first = await context.cookies();
    // `wzdr open` a second time, as anybody does: the browser has one session, the new one.
    const second = await context.newPage();
    await open(second);
    const port = new URL(page.url()).port;
    const old = first.find((cookie) => cookie.name === `wzdr_session_${port}`);
    expect(old?.value).toBeTruthy();
    expect((await context.cookies()).map((cookie) => cookie.value)).not.toContain(old?.value);

    // The first tab goes on, live, with the new session.
    const card = rig.wzdrJson<{ id: number }>(['card', 'create', 'After', '--status', 'backlog']);
    await expect(page.locator(`[data-card-id="${card.id}"]`)).toBeVisible({ timeout: 15_000 });

    await second.goto(rig.url('/settings', false));
    await second.getByRole('button', { name: 'Sign out' }).click();
    const asking = 'Run wzdr open in a terminal: the page opens signed in.';
    await expect(second.getByText(asking)).toBeVisible();
    await expect(page.getByText(asking)).toBeVisible({ timeout: 10_000 });
    expect(await page.evaluate(() => window.localStorage.getItem('wzdr.proof'))).toBeNull();
  } finally {
    await rig.stop();
  }
});

test('t10f_localhost_leads_to_the_one_address_of_the_page_signed_in_there', async ({
  page,
  context,
}) => {
  const rig = await Rig.create({ withProject: true });
  try {
    const signed = rig.wzdrJson<{ page: string; code: string }>(['open']);
    const { port } = new URL(signed.page);
    // The code of an address survives the way there.
    await page.goto(`http://localhost:${port}/board#code=${signed.code}`);
    await expect(page.locator('[data-column="backlog"]')).toBeVisible();
    expect(new URL(page.url()).origin).toBe(`http://127.0.0.1:${port}`);
    const second = await context.newPage();
    await second.goto(`http://localhost:${port}/board`);
    await expect(second.locator('[data-column="backlog"]')).toBeVisible();
    // Nothing of the session is kept for `localhost`, which another program may answer to.
    expect((await context.cookies(`http://localhost:${port}/`)).length).toBe(0);
  } finally {
    await rig.stop();
  }
});
