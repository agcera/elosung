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

test('search engines get a title, description and address for each public page', async ({ page, request }) => {
  const description = page.locator('meta[name="description"]');
  const canonical = page.locator('link[rel="canonical"]');
  await page.goto('/');
  await expect(page).toHaveTitle('E,Losung Ltd: home and business supplies in Rwanda');
  await expect(canonical).toHaveAttribute('href', 'https://elosung.rw/');
  await expect(description).toHaveCount(1);
  await page.getByRole('link', { name: 'View all products' }).click();
  await expect(page).toHaveTitle('Products | E,Losung Ltd');
  await expect(canonical).toHaveAttribute('href', 'https://elosung.rw/catalogue');
  await expect(description).toHaveAttribute('content', /^All products from/);
  await page.goto('/quote');
  await expect(page).toHaveTitle('Request a quote | E,Losung Ltd');
  await page.goto('/sign-in');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await expect(canonical).toHaveCount(0);

  const robots = await (await request.get('/robots.txt')).text();
  expect(robots).toContain('Sitemap: https://elosung.rw/sitemap.xml');
  expect(await (await request.get('/sitemap.xml')).text()).toContain('<loc>https://elosung.rw/catalogue</loc>');
});

test('the site can be installed as an app', async ({ page, request }) => {
  await page.goto('/');
  await expect(page.locator('link[rel="manifest"]')).toHaveAttribute('href', '/manifest.json');
  const manifest = await (await request.get('/manifest.json')).json();
  for (const src of [...manifest.icons.map((i: { src: string }) => i.src), '/apple-touch-icon.png']) {
    expect((await request.get(src)).headers()['content-type'], src).toBe('image/png');
  }
  await page.goto(manifest.start_url);
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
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

test('a search without matches offers all products again', async ({ page }) => {
  await page.goto('/catalogue');
  await page.getByRole('textbox', { name: 'Search' }).fill('zzzz');
  await expect(page.getByText('No products found')).toBeVisible();
  await page.getByRole('button', { name: 'Show all products' }).click();
  await expect(page.getByRole('button', { name: 'Add to quote' }).first()).toBeVisible();
});

test('an unknown address shows the not-found page with a way home', async ({ page }) => {
  await page.goto('/no-such-page');
  await expect(page.getByRole('heading', { name: 'We can’t find that page' })).toBeVisible();
  await page.getByRole('button', { name: 'Go to the homepage' }).click();
  await expect(page.getByRole('heading', { name: /Everything your home/ })).toBeVisible();
});

test('protected pages send a signed-out visitor to sign-in', async ({ page }) => {
  await page.goto('/audit');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
});
