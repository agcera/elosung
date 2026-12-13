import { expect, test, type Page } from '@playwright/test';

const email = process.env.E2E_ADMIN_EMAIL;
const password = process.env.E2E_ADMIN_PASSWORD;

// One sign-in per project: sign-ins are rate-limited, and a refresh token cannot be shared
// between browser contexts because the API revokes a reused one.
test.describe.configure({ mode: 'serial' });
test.skip(!email || !password, 'set E2E_ADMIN_EMAIL and E2E_ADMIN_PASSWORD');

let page: Page;

test.beforeAll(async ({ browser }, info) => {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch, baseURL } = info.project.use;
  page = await browser.newPage({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch, baseURL });
  await page.goto('/sign-in');
  await page.getByLabel('Email or username').fill(email!);
  await page.getByLabel('Password').fill(password!);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
});

test.afterAll(async () => {
  await page.close();
});

test('admin sees the dashboard', async () => {
  await expect(page.getByText('Sales this month')).toBeVisible();
});

test('admin runs the store comparison report', async () => {
  await page.goto('/reports');
  await page.getByRole('radio', { name: 'Store comparison' }).click();
  await page.getByRole('button', { name: 'Show report' }).click();
  await expect(page.getByText('Net profit').first()).toBeVisible();
  await expect(page.getByText('Owed now').first()).toBeVisible();
});

test('admin opens an audit entry', async () => {
  await page.goto('/audit');
  await expect(page.getByRole('heading', { name: 'Audit log' })).toBeVisible();
  await page.getByRole('button', { name: /· (Added|Changed|Deleted)/ }).first().click();
  await expect(page.getByText('By', { exact: true })).toBeVisible();
});

test('admin sees business settings and quote requests', async () => {
  await page.goto('/settings');
  await expect(page.getByText('Business settings')).toBeVisible();
  await expect(page.getByLabel('Proforma validity (days)')).toBeVisible();
  await page.goto('/quote-requests');
  await expect(page.getByRole('heading', { name: 'Quote requests' })).toBeVisible();
});

test('signing out returns to the sign-in screen', async () => {
  await page.goto('/settings');
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
});
