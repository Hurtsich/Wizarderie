import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'e2e',
  reporter: 'list',
  forbidOnly: Boolean(process.env.CI),
});
