import { chromium, defineConfig } from '@playwright/test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

function resolveChromiumExecutable(): string | undefined {
  if (process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH) {
    return process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
  }
  const defaultPath = chromium.executablePath();
  if (fs.existsSync(defaultPath)) {
    return undefined;
  }
  const cacheDir = path.join(os.homedir(), '.cache', 'ms-playwright');
  if (!fs.existsSync(cacheDir)) {
    return undefined;
  }
  const entries = fs
    .readdirSync(cacheDir)
    .filter((name) => name.startsWith('chromium_headless_shell-'))
    .sort()
    .reverse();
  for (const entry of entries) {
    const candidate = path.join(
      cacheDir,
      entry,
      'chrome-headless-shell-linux64',
      'chrome-headless-shell',
    );
    if (fs.existsSync(candidate)) {
      const revision = entry.slice('chromium_headless_shell-'.length);
      console.error(
        `[playwright] pinned browser missing (${defaultPath}); falling back to unpinned revision ${revision}`,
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
  use: executablePath ? { launchOptions: { executablePath } } : undefined,
});
