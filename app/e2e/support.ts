import { expect, test as base, type BrowserContext, type Page } from '@playwright/test';
import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '../..');
const TARGET_DIR = process.env.CARGO_TARGET_DIR
  ? path.resolve(REPO_ROOT, process.env.CARGO_TARGET_DIR)
  : path.join(REPO_ROOT, 'target');

export const WZDR_BIN = path.join(TARGET_DIR, 'release', 'wzdr');

const CLEAN_PATH = '/usr/local/bin:/usr/bin:/bin';

export interface RigOptions {
  withProject?: boolean;
  fakeHarness?: boolean;
  verifyCmd?: string;
  /** A folder put first on the `PATH` of the server and of every `wzdr` call (a stand-in sandbox program). */
  pathFirst?: string;
}

export class Rig {
  readonly root: string;
  readonly home: string;
  readonly repo: string;
  readonly userHome: string;
  private pathFirst = '';
  private server: ChildProcess | null = null;
  private port = 0;
  private userToken = '';

  private constructor(root: string) {
    this.root = root;
    this.home = path.join(root, 'home');
    this.repo = path.join(root, 'repo');
    this.userHome = path.join(root, 'user');
  }

  static async create(options: RigOptions = {}): Promise<Rig> {
    if (!fs.existsSync(WZDR_BIN)) {
      throw new Error(`wzdr binary not found at ${WZDR_BIN} (run 'make build' first)`);
    }

    const tmpParent = path.join(REPO_ROOT, '.tmp');
    fs.mkdirSync(tmpParent, { recursive: true });
    const root = fs.mkdtempSync(path.join(tmpParent, 'e2e-'));
    const rig = new Rig(root);
    rig.pathFirst = options.pathFirst ?? '';

    fs.mkdirSync(rig.home, { recursive: true });
    fs.mkdirSync(rig.repo, { recursive: true });
    fs.mkdirSync(rig.userHome, { recursive: true });

    rig.git(['init', '-q', '-b', 'main']);
    rig.git(['config', 'user.name', 'Test']);
    rig.git(['config', 'user.email', 'test@wzdr.invalid']);
    fs.writeFileSync(path.join(rig.repo, 'README.md'), 'demo\n');
    rig.git(['add', 'README.md']);
    rig.git(['commit', '-qm', 'start']);

    try {
      await rig.startServer();

      if (options.withProject) {
        rig.wzdr(['init']);
      }
      if (options.fakeHarness) {
        rig.wzdr(['role', 'set', 'worker', '--harness', 'fake']);
      }
      if (options.verifyCmd !== undefined) {
        rig.wzdr(['project', 'set', 'repo', '--verify', options.verifyCmd]);
      }
    } catch (err) {
      await rig.stop().catch(() => {});
      throw err;
    }

    return rig;
  }

  private env(): NodeJS.ProcessEnv {
    return {
      PATH: this.pathFirst ? `${this.pathFirst}:${CLEAN_PATH}` : CLEAN_PATH,
      HOME: this.userHome,
      LANG: 'C.UTF-8',
      WZDR_HOME: this.home,
      WZDR_FAKE_HARNESS: '1',
    };
  }

  private git(args: string[]): string {
    return execFileSync('git', args, {
      cwd: this.repo,
      env: this.env(),
      encoding: 'utf8',
    });
  }

  wzdr(args: string[]): string {
    return execFileSync(WZDR_BIN, args, {
      cwd: this.repo,
      env: this.env(),
      encoding: 'utf8',
    });
  }

  wzdrJson<T = unknown>(args: string[]): T {
    const out = this.wzdr(['--json', ...args]);
    return JSON.parse(out) as T;
  }

  private async startServer(): Promise<void> {
    const logPath = path.join(this.root, 'serve.log');
    const logFd = fs.openSync(logPath, 'w');
    const child = spawn(WZDR_BIN, ['serve', '--port', '0'], {
      cwd: this.repo,
      env: this.env(),
      stdio: ['ignore', 'ignore', logFd],
    });
    fs.closeSync(logFd);
    this.server = child;

    const serverJsonPath = path.join(this.home, 'server.json');
    // The core suite gives its server the same thirty seconds (crates/wzdr/tests/support.rs): a
    // loaded disk can take more than fifteen to answer (three red runs on the 24th of December).
    const deadline = Date.now() + 30_000;
    while (Date.now() < deadline) {
      if (child.exitCode !== null) {
        const log = fs.readFileSync(logPath, 'utf8');
        throw new Error(`wzdr serve exited early (${child.exitCode}): ${log}`);
      }
      if (fs.existsSync(serverJsonPath)) {
        try {
          const info = JSON.parse(fs.readFileSync(serverJsonPath, 'utf8')) as {
            pid?: number;
            port?: number;
          };
          if (info.pid === child.pid && typeof info.port === 'number' && info.port > 0) {
            const res = await fetch(`http://127.0.0.1:${info.port}/api/health`);
            if (res.ok) {
              this.port = info.port;
              this.userToken = fs.readFileSync(path.join(this.home, 'token'), 'utf8').trim();
              return;
            }
          }
        } catch {
          // Server still starting up.
        }
      }
      await new Promise((r) => setTimeout(r, 50));
    }
    throw new Error('Timed out waiting for wzdr serve to become healthy');
  }

  /** The address of a page: the board's by default, with the token the page keeps and strips. */
  url(path = '/board', withToken = true): string {
    const base = `http://127.0.0.1:${this.port}${path}`;
    return withToken ? `${base}#token=${this.userToken}` : base;
  }

  get token(): string {
    return this.userToken;
  }

  async stop(): Promise<void> {
    try {
      this.wzdr(['stop']);
    } catch {
      // Ignore if already stopped.
    }
    if (this.server && this.server.exitCode === null) {
      this.server.kill('SIGKILL');
      await new Promise<void>((resolve) => {
        this.server?.once('exit', () => resolve());
        setTimeout(resolve, 1_000);
      });
    }
    this.server = null;
    fs.rmSync(this.root, { recursive: true, force: true });
  }
}

export interface PageGuards {
  assertClean: () => void;
}

export function attachPageGuards(page: Page): PageGuards {
  const consoleErrors: string[] = [];
  const pageErrors: string[] = [];
  const failedRequests: string[] = [];

  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      consoleErrors.push(msg.text());
    }
  });
  page.on('pageerror', (err) => {
    pageErrors.push(err.message);
  });
  page.on('requestfailed', (req) => {
    // A page that is left (a full navigation) cuts the requests it still has in flight, the live stream
    // and the home page's reads alike: the browser calls it ERR_ABORTED, and that is not a failure. Any
    // other error text, and any 4xx/5xx answer (below), stays red.
    // The same for a picture still on its way. A missing one answers 4xx, or does not decode where a spec looks.
    const cut = req.url().includes('/api/') || req.resourceType() === 'image';
    if (cut && req.failure()?.errorText === 'net::ERR_ABORTED') return;
    failedRequests.push(`${req.method()} ${req.url()}: ${req.failure()?.errorText ?? 'failed'}`);
  });
  page.on('response', (res) => {
    if (res.status() >= 400) {
      failedRequests.push(`${res.status()} ${res.url()}`);
    }
  });

  return {
    assertClean() {
      expect(consoleErrors, 'console errors').toEqual([]);
      expect(pageErrors, 'page errors').toEqual([]);
      expect(failedRequests, 'failed HTTP requests').toEqual([]);
    },
  };
}

export async function assertNoHorizontalOverflow(
  page: Page,
  widths: number[] = [1280, 390],
): Promise<void> {
  for (const width of widths) {
    await page.setViewportSize({ width, height: 844 });
    const dims = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      clientWidth: document.documentElement.clientWidth,
    }));
    expect(dims.scrollWidth, `overflow at width ${width}px`).toBeLessThanOrEqual(dims.clientWidth);
  }
}

/**
 * Writes `light` under the theme's key before every page of the context opens, **when the key holds
 * nothing**: no suite depends on the hour it runs at, a spec that sets a mode keeps it, and so does a page that
 * saved one before a reload (plan §12.5).
 */
export async function pinTheme(context: BrowserContext): Promise<void> {
  await context.addInitScript(() => {
    try {
      if (window.localStorage.getItem('wzdr.theme') === null) {
        window.localStorage.setItem('wzdr.theme', 'light');
      }
    } catch {
      // A page with no storage (about:blank) has no theme to pin.
    }
  });
}

/**
 * Navigates to `url` and waits until the page follows the journal: `html[data-stream="live"]`
 * (the page's one stream is up — its own, or the tab that holds it for the browser's others —
 * so any `rig.wzdr(...)` mutation run afterwards cannot be missed).
 */
export async function gotoWithStream(page: Page, url: string): Promise<void> {
  await page.goto(url);
  await page.waitForSelector('html[data-stream="live"]', { timeout: 15_000 });
}

/** Playwright's `test`, with every context pinned to the light theme. */
export const test = base.extend({
  context: async ({ context }, use) => {
    await pinTheme(context);
    await use(context);
  },
});

/** Opens the settings page (if not already there) and selects `tab` by id or accessible name. */
export async function openSettingsTab(page: Page, tab: string): Promise<void> {
  if (!new URL(page.url()).pathname.startsWith('/settings')) {
    await page.getByRole('navigation').getByRole('link', { name: /^Settings/ }).click();
  }
  const byId = page.locator(`#settings-tab-${tab}`);
  if ((await byId.count()) > 0) {
    await byId.click();
  } else {
    await page.getByRole('tab', { name: tab }).click();
  }
}
