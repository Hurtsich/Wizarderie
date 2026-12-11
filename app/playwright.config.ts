import { chromium, defineConfig } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';

function headlessShellBinary(revisionDir: string): string {
  return path.join(
    revisionDir,
    'chrome-headless-shell-linux64',
    'chrome-headless-shell',
  );
}

function resolveChromiumExecutable(): string | undefined {
  if (process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH) {
    return process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
  }
  const defaultPath = chromium.executablePath();
  const revDir = path.dirname(path.dirname(defaultPath));
  const cacheDir = path.dirname(revDir);
  const match = /^chromium-(.+)$/.exec(path.basename(revDir));
  const pinnedHeadlessPath = match
    ? headlessShellBinary(path.join(cacheDir, `chromium_headless_shell-${match[1]}`))
    : undefined;

  if (
    (pinnedHeadlessPath && fs.existsSync(pinnedHeadlessPath)) ||
    fs.existsSync(defaultPath)
  ) {
    return undefined;
  }
  if (!fs.existsSync(cacheDir)) {
    return undefined;
  }
  const entries = fs
    .readdirSync(cacheDir)
    .filter((name) => name.startsWith('chromium_headless_shell-'))
    .sort()
    .reverse();
  for (const entry of entries) {
    const candidate = headlessShellBinary(path.join(cacheDir, entry));
    if (fs.existsSync(candidate)) {
      const revision = entry.slice('chromium_headless_shell-'.length);
      const missingTarget = pinnedHeadlessPath ?? defaultPath;
      console.error(
        `[playwright] pinned browser missing (${missingTarget}); falling back to unpinned revision ${revision}`,
      );
      return candidate;
    }
  }
  return undefined;
}

const executablePath = resolveChromiumExecutable();

export default defineConfig({
  testDir: 'e2e',
  reporter: 'list',
  forbidOnly: Boolean(process.env.CI),
  // The page follows the browser's language: pinned, so that a French machine plays the same run.
  use: {
    locale: 'en-US',
    ...(executablePath ? { launchOptions: { executablePath } } : {}),
  },
});
