import { expect, test, type Page } from '@playwright/test';

import { activate, adminApi, choose, env, newPage, pick, signIn } from './support';

// One business day across every role, in order: the admin buys stock and sends some to a branch,
// the branch manager sells and takes a payment, a marketer quotes, the manager turns the quote
// into an invoice, and the customer sees both invoices and what they owe.
test.describe.configure({ mode: 'serial' });

const run = Date.now().toString(36).toUpperCase().slice(-5);
const staffPassword = `flow-${run}-river-stone`;
const people = {
  manager: `mgr-${run.toLowerCase()}@example.test`,
  marketer: `mkt-${run.toLowerCase()}@example.test`,
  customer: `cust-${run.toLowerCase()}@example.test`,
};
const product = `Flow socket ${run}`;
const branch = `Branch ${run}`;
const customer = `Flow Customer ${run}`;

let admin: Page;
let manager: Page;

test.beforeAll(async ({ browser, request }, info) => {
  const api = await adminApi(request);
  const stores = (await api.get('/stores')) as { id: string; name: string; store_type: string }[];
  if (!stores.some((s) => s.store_type === 'MAIN')) {
    await api.post('/stores', { code: 'MAIN', name: 'Main store', location: 'Kigali', store_type: 'MAIN' });
  }
  const br = await api.post('/stores', { code: `B${run}`, name: branch, location: 'Musanze', store_type: 'BRANCH' });
  const cat = await api.post('/categories', { name_en: `Flow ${run}`, name_rw: `Flow ${run}` });
  await api.post('/products', { category_id: cat.id, sku: `FLOW-${run}`, name_en: product, name_rw: product, unit: 'pc', price: '3000' });
  await api.post('/suppliers', { company_name: `Flow Supplier ${run}`, contact_person: 'Sam', phone: '0788000000' });
  await api.post('/users', { full_name: `Flow Manager ${run}`, role: 'STORE_MANAGER', email: people.manager, store_id: br.id });
  await api.post('/users', { full_name: `Flow Marketer ${run}`, role: 'MARKETER', email: people.marketer });

  admin = await newPage(browser, info);
  await signIn(admin, env.email!, env.password!);
});

test.afterAll(async () => {
  await admin?.close();
  await manager?.close();
});

test('admin receives a purchase into the main store and transfers part of it to the branch', async () => {
  await admin.goto('/purchases/new');
  await pick(admin, 'Supplier', `Flow Supplier ${run}`);
  await pick(admin, 'Add product', product);
  await admin.getByLabel('Quantity (pc)').fill('20');
  await admin.getByLabel('Unit cost').fill('2000');
  await admin.getByRole('button', { name: 'Save' }).click();
  await expect(admin.getByRole('heading', { name: /^PUR-/ })).toBeVisible();

  const chooser = admin.waitForEvent('filechooser');
  await admin.getByRole('button', { name: 'Attach a file' }).click();
  await (await chooser).setFiles({ name: 'supplier bill.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4\n%%EOF\n') });
  await expect(admin.getByText('supplier bill.pdf')).toBeVisible();
  const download = admin.waitForEvent('download');
  await admin.getByRole('button', { name: 'Download' }).click();
  expect((await download).suggestedFilename()).toBe('supplier bill.pdf');

  await admin.goto('/transfers/new');
  await choose(admin, 'From store', 'Main');
  await choose(admin, 'To store', branch);
  await pick(admin, 'Add product', product);
  await admin.getByLabel('Quantity (pc)').fill('10');
  await admin.getByRole('button', { name: 'Save' }).click();
  await expect(admin.getByRole('heading', { name: /^TRF-/ })).toBeVisible();
});

test('branch manager activates, sells to a new customer, posts the invoice and takes a payment', async ({ browser }, info) => {
  manager = await newPage(browser, info);
  await activate(manager, people.manager, staffPassword);
  await signIn(manager, people.manager, staffPassword);

  await manager.goto('/sales/new');
  await manager.getByRole('radio', { name: 'New customer' }).click();
  await manager.getByLabel('Full name').fill(customer);
  await manager.getByLabel('Phone').fill('0788123123');
  await manager.getByLabel('Email (optional)').fill(people.customer);
  await pick(manager, 'Add product', product);
  await manager.getByLabel('Quantity (pc)').fill('4');
  await manager.getByRole('button', { name: 'Save draft' }).click();
  await expect(manager.getByRole('heading', { name: 'Draft' })).toBeVisible();

  await manager.getByRole('checkbox', { name: /I checked the batches/ }).click();
  await manager.getByRole('button', { name: 'Post invoice' }).click();
  await expect(manager.getByRole('heading', { name: /^INV-/ })).toBeVisible();

  await manager.getByRole('button', { name: 'Record payment' }).click();
  await manager.getByLabel('Amount').fill('12000');
  await manager.getByRole('button', { name: 'Save' }).click();
  await expect(manager.getByRole('heading', { name: /^PAY-/ })).toBeVisible();

  await manager.goto('/customers');
  await manager.getByText(customer).first().click();
  await manager.getByRole('button', { name: 'Invite to the app' }).click();
  await expect(manager.getByText('Invitation sent.')).toBeVisible();
});

test('marketer activates and issues a proforma for that customer', async ({ browser }, info) => {
  const marketer = await newPage(browser, info);
  await activate(marketer, people.marketer, staffPassword);
  await signIn(marketer, people.marketer, staffPassword);
  await marketer.goto('/proformas/new');
  await pick(marketer, 'Customer', customer);
  await pick(marketer, 'Add product', product);
  await marketer.getByLabel('Quantity (pc)').fill('2');
  await marketer.getByRole('button', { name: 'Issue proforma' }).click();
  await expect(marketer.getByRole('heading', { name: /^PRO-/ })).toBeVisible();
  await marketer.close();
});

test('branch manager turns the proforma into a posted invoice', async () => {
  await manager.goto('/proformas');
  await manager.getByText(customer).first().click();
  await manager.getByRole('button', { name: 'Make a sale from this' }).click();
  await manager.getByRole('button', { name: 'Save draft' }).click();
  await expect(manager.getByRole('heading', { name: 'Draft' })).toBeVisible();
  await manager.getByRole('checkbox', { name: /I checked the batches/ }).click();
  await manager.getByRole('button', { name: 'Post invoice' }).click();
  await expect(manager.getByRole('heading', { name: /^INV-/ })).toBeVisible();
});

test('customer activates and sees both invoices and what is still owed', async ({ browser }, info) => {
  const page = await newPage(browser, info);
  await activate(page, people.customer, staffPassword);
  await signIn(page, people.customer, staffPassword);
  await expect(page.getByText('Amount you owe')).toBeVisible();
  await expect(page.getByText('6,000').first()).toBeVisible();
  await page.goto('/invoices');
  await expect(page.getByText(/INV-/)).toHaveCount(2);
  await page.close();
});
