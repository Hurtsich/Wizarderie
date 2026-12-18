import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    fs: {
      allow: ['.', '../docs'],
    },
  },
  test: {
    environment: 'jsdom',
    // `e2e/` belongs to Playwright.
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
