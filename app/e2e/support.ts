/// <reference types="node" />
import { expect, type APIRequestContext, type Browser, type Page, type TestInfo } from '@playwright/test';
import { readFileSync } from 'node:fs';

/** Set by e2e/stack.ts for this run. */
export const env = {
  email: process.env.E2E_ADMIN_EMAIL,
  password: process.env.E2E_ADMIN_PASSWORD,
  mailLog: process.env.E2E_MAIL_LOG,
  apiUrl: `${process.env.E2E_API_URL}/api/v1`,
};

/** Applies the connect-src rule of deploy/ansible/templates/Caddyfile.j2, which the dev server does not send. */
export async function enforceConnectPolicy(page: Page) {
  await page.addInitScript((policy) => {
    const add = () => {
      if (!document.head) return false;
      const meta = document.createElement('meta');
      meta.httpEquiv = 'Content-Security-Policy';
      meta.content = policy;
      document.head.prepend(meta);
      return true;
    };
    if (!add()) {
      const seen = new MutationObserver(() => add() && seen.disconnect());
      seen.observe(document, { childList: true, subtree: true });
    }
  }, `connect-src 'self' ${process.env.E2E_API_URL} ws:`);
}

/** A page with the project's device settings; one per person in a flow. */
export async function newPage(browser: Browser, info: TestInfo): Promise<Page> {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch, baseURL } = info.project.use;
  const page = await browser.newPage({ viewport, userAgent, deviceScaleFactor, isMobile, hasTouch, baseURL });
  await enforceConnectPolicy(page);
  return page;
}

export async function signIn(page: Page, identifier: string, password: string) {
  await page.goto('/sign-in');
  await page.getByLabel('Email or username').fill(identifier);
  await page.getByRole('textbox', { name: 'Password', exact: true }).fill(password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
}

/** The newest activation or reset link mailed to `to`, read from the SMTP sink's log. */
export async function mailedLink(to: string): Promise<string> {
  for (let i = 0; i < 40; i++) {
    const messages = readFileSync(env.mailLog!, 'utf8').split('\n=====\n');
    const mine = messages.filter((m) => new RegExp(`^To: .*${to.replace(/[.+]/g, '\\$&')}`, 'm').test(m));
    const link = mine
      .map((m) => m.replace(/=\r?\n/g, '').replace(/=3D/g, '=').match(/https?:\/\/\S+?(\/(activate|reset-password)\?token=[A-Za-z0-9_-]+)/))
      .findLast(Boolean);
    if (link) return link[1];
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`no link mailed to ${to}`);
}

export async function activate(page: Page, to: string, password: string) {
  await page.goto(await mailedLink(to));
  await page.getByRole('textbox', { name: 'New password', exact: true }).fill(password);
  await page.getByRole('textbox', { name: 'Confirm password', exact: true }).fill(password);
  await page.getByRole('button', { name: 'Set password' }).click();
  await expect(page.getByText('Your password is set. You can sign in now.')).toBeVisible();
}

/** Opens a pick field and chooses the row with this text. */
export async function pick(page: Page, field: string, row: string | RegExp) {
  await page.getByRole('button', { name: field, exact: true }).click();
  await page.getByText(row).first().click();
}

export async function choose(page: Page, field: string, option: string) {
  await page.getByRole('button', { name: field, exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: option, exact: true }).click();
}

/** Admin API session for arranging data the flow starts from. */
export async function adminApi(request: APIRequestContext) {
  const res = await request.post(`${env.apiUrl}/auth/login`, { data: { identifier: env.email, password: env.password, client: 'mobile' } });
  expect(res.ok(), await res.text()).toBeTruthy();
  const token = (await res.json()).access_token as string;
  const call = async (method: 'GET' | 'POST', path: string, data?: unknown) => {
    const r = await request.fetch(`${env.apiUrl}${path}`, { method, data, headers: { Authorization: `Bearer ${token}` } });
    expect(r.ok(), `${method} ${path}: ${await r.text()}`).toBeTruthy();
    return r.json();
  };
  return { get: (path: string) => call('GET', path), post: (path: string, data: unknown) => call('POST', path, data) };
}
