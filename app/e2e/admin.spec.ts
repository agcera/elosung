import { createHmac, randomUUID } from 'node:crypto';

import { expect, test, type APIRequestContext, type Page } from '@playwright/test';

import { choose, newPage } from './support';

const email = process.env.E2E_ADMIN_EMAIL;
const password = process.env.E2E_ADMIN_PASSWORD;

// One sign-in per project: sign-ins are rate-limited, and a refresh token cannot be shared
// between browser contexts because the API revokes a reused one.
test.describe.configure({ mode: 'serial' });

const apkUrl = 'https://expo.dev/artifacts/eas/e2e.apk';
let page: Page;

/** Sends the signed report Expo sends when an Android build has finished. */
async function reportAndroidBuild(request: APIRequestContext) {
  const data = JSON.stringify({
    id: randomUUID(),
    platform: 'android',
    status: 'finished',
    artifacts: { buildUrl: apkUrl },
    metadata: { appVersion: '0.1.0', appBuildVersion: '7', buildProfile: 'production' },
    completedAt: '2027-01-01T10:00:00.000Z',
    expirationDate: '2099-01-01T10:00:00.000Z',
  });
  const signature = createHmac('sha1', process.env.E2E_EXPO_WEBHOOK_SECRET!).update(data).digest('hex');
  const res = await request.post(`${process.env.E2E_API_URL}/api/v1/app-builds/expo`, {
    data,
    headers: { 'content-type': 'application/json', 'expo-signature': `sha1=${signature}` },
  });
  expect(res.status()).toBe(204);
}

test.beforeAll(async ({ browser, request }, info) => {
  await reportAndroidBuild(request);
  page = await newPage(browser, info);
  await page.goto('/sign-in');
  await page.getByLabel('Email or username').fill(email!);
  await page.getByRole('textbox', { name: 'Password', exact: true }).fill(password!);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
});

test.afterAll(async () => {
  await page.close();
});

test('admin sees the dashboard', async () => {
  await expect(page.getByText('Sales this month')).toBeVisible();
});

test('an Android build reported by Expo is offered on the dashboard', async () => {
  await expect(page.getByText('Version 0.1.0 (7), 01/01/2027')).toBeVisible();
  await page.context().route(apkUrl, (route) => route.fulfill({ body: 'apk' }));
  const opened = page.context().waitForEvent('page');
  await page.getByRole('button', { name: 'Download' }).click();
  const download = await opened;
  await expect.poll(() => download.url()).toBe(apkUrl);
  await download.close();
});

test('the homepage opened from the dashboard shares no gradient names with the one under it', async () => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Dashboard' }).click();
  await expect(page.getByText('Sales this month')).toBeVisible();
  if (test.info().project.name === 'phone') return;
  await page.getByRole('link', { name: 'Home' }).first().click();
  await expect(page.getByRole('heading', { name: /Everything your home/ }).last()).toBeVisible();
  const ids = await page.locator('svg [id]').evaluateAll((els) => els.map((e) => e.id));
  expect(ids.length).toBeGreaterThan(0);
  expect(new Set(ids).size).toBe(ids.length);
});

test('admin runs the full business report per store and per day', async () => {
  await page.goto('/reports');
  if (test.info().project.name === 'phone') await choose(page, 'Report', 'Full business report');
  else await page.getByRole('radio', { name: 'Full business report' }).click();
  await page.getByRole('button', { name: 'Show report' }).click();
  await expect(page.getByText('Net profit').first()).toBeVisible();
  await expect(page.getByText('Debts now').first()).toBeVisible();
  await choose(page, 'Group by', 'Day');
  await page.getByRole('button', { name: 'Show report' }).click();
  await expect(page.getByText('Debts now')).toHaveCount(0);
});

test('a product opens in a dialog and is edited on its own page', async () => {
  await page.goto('/products');
  await page.getByText('Socket', { exact: true }).first().click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('3,000').first()).toBeVisible();
  await dialog.getByRole('button', { name: 'Edit' }).click();
  await expect(page.getByLabel('Name (English)')).toHaveValue('Socket');
});

test('a new product is created with its picture', async () => {
  const name = `Cable ${test.info().project.name}`;
  await page.goto('/products/new');
  expect(await page.evaluate(() => fetch(URL.createObjectURL(new Blob(['x']))).then(() => 'read', () => 'blocked'))).toBe('blocked');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Add picture' }).click();
  await (await chooser).setFiles('assets/icon.png');
  await expect(page.getByRole('button', { name: 'Change picture' })).toBeVisible();
  await choose(page, 'Category', 'Electrical');
  await page.getByLabel('Name (English)').fill(name);
  await page.getByLabel('Name (Kinyarwanda)').fill(name);
  await page.getByLabel('Unit').fill('m');
  await page.getByLabel('Selling price').fill('1500');
  await page.getByRole('button', { name: 'Create' }).click();
  const picture = page.getByRole('dialog').locator('img');
  await expect(picture).toHaveCount(1);
  const src = await picture.getAttribute('src');
  expect((await page.request.get(src!)).headers()['content-type']).toContain('image/');
});

test('a refused picture keeps the new product and opens it to try again', async () => {
  const name = `Lamp ${test.info().project.name}`;
  await page.goto('/products/new');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Add picture' }).click();
  await (await chooser).setFiles({ name: 'lamp.png', mimeType: 'image/png', buffer: Buffer.from('not an image') });
  await expect(page.getByRole('button', { name: 'Change picture' })).toBeVisible();
  await choose(page, 'Category', 'Electrical');
  await page.getByLabel('Name (English)').fill(name);
  await page.getByLabel('Name (Kinyarwanda)').fill(name);
  await page.getByLabel('Unit').fill('pc');
  await page.getByLabel('Selling price').fill('2000');
  await page.getByRole('button', { name: 'Create' }).click();
  await expect(page.getByText('its picture was not saved')).toBeVisible();
  await expect(page.getByLabel('Name (English)')).toHaveValue(name);
  const retry = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Add picture' }).click();
  await (await retry).setFiles('assets/icon.png');
  await expect(page.getByRole('button', { name: 'Change picture' })).toBeVisible();
  await expect(page.getByText('its picture was not saved')).toHaveCount(0);
});

test('admin opens an audit entry', async () => {
  await page.goto('/audit');
  await expect(page.getByRole('heading', { name: 'Audit log' })).toBeVisible();
  await page.getByText(/(^|· )(Added|Changed|Deleted)$/).first().click();
  await expect(page.getByRole('dialog').getByText('By', { exact: true })).toBeVisible();
});

test('admin sees who is online and what they did', async () => {
  await page.goto('/activity');
  await expect(page.getByRole('heading', { name: 'Activity', exact: true })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Users over time' })).toBeVisible();
  await expect(page.getByText('Nobody is using the app right now.')).toHaveCount(0, { timeout: 15_000 });
  await page.getByRole('radio', { name: 'Minutes' }).click();
  await expect(page.getByRole('button', { name: /^\d\d:\d\d · Users: [1-9]\d*$/ }).first()).toBeVisible();
  await page.getByText('Screen opened').last().click();
  await expect(page.getByRole('dialog').getByText('IP address', { exact: true })).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: 'Close' }).last().click();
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
