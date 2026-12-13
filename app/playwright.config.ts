import { defineConfig, devices } from '@playwright/test';

/**
 * End-to-end tests against a running web app and API (see README "Tests").
 * E2E_BASE_URL defaults to the Expo web dev server.
 */
export default defineConfig({
  testDir: './e2e',
  timeout: 60_000,
  retries: 0,
  reporter: 'list',
  use: {
    baseURL: process.env.E2E_BASE_URL ?? 'http://localhost:8081',
    trace: 'retain-on-failure',
  },
  projects: [
    { name: 'signed-out', testMatch: /sign-in\.spec\.ts/ },
    { name: 'desktop', testMatch: /admin\.spec\.ts/, use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } },
    { name: 'phone', testMatch: /admin\.spec\.ts/, use: { ...devices['Pixel 7'] } },
    { name: 'flows', testMatch: /flows\.spec\.ts/, use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } },
  ],
});

