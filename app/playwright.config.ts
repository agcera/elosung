import { defineConfig, devices } from '@playwright/test';

import { webOrigin } from './e2e/stack';

/** End-to-end tests; e2e/stack.ts starts a throwaway database, API, mail sink and web app (see README "Tests"). */
export default defineConfig({
  testDir: './e2e',
  globalSetup: './e2e/stack.ts',
  timeout: 60_000,
  retries: 0,
  reporter: 'list',
  use: {
    baseURL: webOrigin,
    trace: 'retain-on-failure',
  },
  projects: [
    { name: 'signed-out', testMatch: /sign-in\.spec\.ts/ },
    { name: 'desktop', testMatch: /admin\.spec\.ts/, use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } },
    { name: 'phone', testMatch: /admin\.spec\.ts/, use: { ...devices['Pixel 7'] } },
    { name: 'flows', testMatch: /flows\.spec\.ts/, use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } },
  ],
});

