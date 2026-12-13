import { expect, test } from '@playwright/test';

test('a wrong password shows an error and stays on sign-in', async ({ page }) => {
  await page.goto('/sign-in');
  await page.getByLabel('Email or username').fill('nobody@example.test');
  await page.getByRole('textbox', { name: 'Password', exact: true }).fill('not-the-password');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByText(/is not correct|Too many attempts/)).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
});

test('the homepage shows the company, popular products and the catalogue', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: /Everything your home/ })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Popular products' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'About us' })).toBeVisible();
  await page.getByRole('link', { name: 'View all products' }).click();
  await expect(page.getByRole('heading', { name: 'Products' })).toBeVisible();
  await expect(page.getByText(/Products found: \d+/)).toBeVisible();
});

test('a chosen product reaches the quote form, which checks required fields', async ({ page }) => {
  await page.goto('/catalogue');
  await page.getByRole('button', { name: 'Add to quote' }).first().click();
  await page.getByRole('link', { name: /Request a quote \(1\)/ }).first().click();
  await expect(page.getByRole('heading', { name: 'Request a quote' })).toBeVisible();
  await expect(page.getByText('No products chosen yet.')).toHaveCount(0);
  await page.getByRole('button', { name: 'Send request' }).click();
  await expect(page.getByText('Enter a phone number.')).toBeVisible();
});

test('protected pages send a signed-out visitor to sign-in', async ({ page }) => {
  await page.goto('/audit');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
});
