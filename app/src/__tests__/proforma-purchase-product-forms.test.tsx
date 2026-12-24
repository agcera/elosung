/// <reference types="jest" />
import { screen, waitFor } from '@testing-library/react-native';

import type { Me } from '../api/client';
import ProductScreen from '../../app/(app)/products/[id]';
import NewProformaScreen from '../../app/(app)/proformas/new';
import NewPurchaseScreen from '../../app/(app)/purchases/new';
import { fill } from '../i18n';
import { alice, en, fakeApi, page, pick, pickDate, press, renderScreen, socket, supplier, type, users, writes } from '../testing/harness';

const mockRouter = { replace: jest.fn(), dismissTo: jest.fn(), back: jest.fn(), push: jest.fn(), canGoBack: () => false };
let mockUser: Me = users.marketer;
let mockParams: Record<string, string> = {};
jest.mock('expo-router', () => ({ useRouter: () => mockRouter, useLocalSearchParams: () => mockParams }));
jest.mock('../auth/AuthProvider', () => ({ useUser: () => mockUser }));
jest.mock('expo-image-picker', () => ({
  launchImageLibraryAsync: async () => ({ canceled: false, assets: [{ uri: 'file://cable.png', mimeType: 'image/png' }] }),
}));
jest.mock('expo-crypto', () => ({ randomUUID: () => 'idem-key-0001' }));

const opt = (label: string) => fill(en.common.optional, { label });

beforeEach(() => {
  mockRouter.replace.mockClear();
  mockRouter.dismissTo.mockClear();
  mockParams = {};
});

describe('new proforma', () => {
  beforeEach(() => {
    mockUser = users.marketer;
  });
  const api = () =>
    fakeApi([
      ['GET', '/customers', { json: page([alice]) }],
      ['GET', '/products', { json: page([socket, { ...socket, id: 'p-free', name_en: 'Free sample', current_price: null }]) }],
      ['POST', '/proformas', { status: 201, json: { id: 'pro-1' } }],
    ]);

  it('needs a customer, a priced product and valid days', async () => {
    const calls = api();
    await renderScreen(<NewProformaScreen />);
    await press(en.proformas.issue);
    expect(await screen.findByText(en.errors.customer_required)).toBeTruthy();
    expect(screen.getByText(en.errors.proforma_empty)).toBeTruthy();
    await pick(en.proformas.addProduct, 'Free sample');
    expect(screen.queryByLabelText(`${en.common.qty} (pc)`)).toBeNull();
    await pick(en.proformas.customer, 'Uwase Builders · Alice Uwase');
    await pick(en.proformas.addProduct, 'Socket');
    await type(opt(en.proformas.validDays), '400');
    await press(en.proformas.issue);
    expect(writes(calls)).toEqual([]);
  });

  it('shows the shortage and the total, then issues it', async () => {
    const calls = api();
    await renderScreen(<NewProformaScreen />);
    await pick(en.proformas.customer, 'Uwase Builders · Alice Uwase');
    await pick(en.proformas.addProduct, 'Socket');
    await type(`${en.common.qty} (pc)`, '12');
    expect(screen.getByText(fill(en.proformas.shortage, { qty: '2' }))).toBeTruthy();
    expect(screen.getAllByText('36,000').length).toBeGreaterThan(0);
    await type(opt(en.proformas.validDays), '14');
    await press(en.proformas.issue);
    await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/proformas/pro-1'));
    expect(writes(calls)[0].body).toEqual({
      customer_id: alice.id,
      language: 'en',
      valid_days: 14,
      notes: null,
      items: [{ product_id: socket.id, qty: '12' }],
    });
  });
});

describe('new purchase', () => {
  beforeEach(() => {
    mockUser = users.admin;
  });
  const api = () =>
    fakeApi([
      ['GET', '/suppliers', { json: page([supplier]) }],
      ['GET', '/products', { json: page([socket]) }],
      ['POST', '/purchases', { status: 201, json: { id: 'pur-1' } }],
    ]);

  it('checks supplier, dates, quantity and cost before posting once', async () => {
    const calls = api();
    await renderScreen(<NewPurchaseScreen />);
    await press(en.common.save);
    expect(await screen.findByText(en.errors.purchase_empty)).toBeTruthy();
    await pick(en.purchases.supplier, 'Supply Co');
    await pickDate(en.purchases.purchaseDate, '2026-12-01');
    await pick(en.purchases.addItem, 'Socket');
    await press(en.common.save);
    expect(screen.getByText(en.errors.invalid_quantity)).toBeTruthy();
    expect(writes(calls)).toEqual([]);

    await type(`${en.common.qty} (pc)`, '20');
    await type(en.purchases.unitCost, '2000');
    await type(opt(en.purchases.extraCost), '500');
    // 20 × (2,000 + 500); profit against today's price of 3,000, then against the new one.
    expect(screen.getAllByText('50,000')).toHaveLength(2);
    expect(screen.getByText(fill(en.purchases.margin, { amount: '500', percent: '16.7' }))).toBeTruthy();
    await type(opt(en.purchases.newPrice), '4000');
    expect(screen.getByText(fill(en.purchases.margin, { amount: '1,500', percent: '37.5' }))).toBeTruthy();
    await press(en.common.save);
    await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/purchases/pur-1'));
    const [post] = writes(calls);
    expect(post.headers['idempotency-key']).toBe('idem-key-0001');
    expect(post.body).toMatchObject({
      supplier_id: supplier.id,
      purchase_date: '2026-12-01',
      items: [{ product_id: socket.id, qty: '20', unit_cost: '2000', extra_unit_cost: '500', selling_price: '4000' }],
    });
  });

  it('creates a supplier without leaving the purchase', async () => {
    const calls = fakeApi([
      ['GET', '/suppliers', { json: page([]) }],
      ['POST', '/suppliers', { status: 201, json: { ...supplier, id: 's-2', company_name: 'New Supplies' } }],
    ]);
    await renderScreen(<NewPurchaseScreen />);
    await press(`+ ${en.suppliers.new}`);
    await type(en.suppliers.company, 'New Supplies');
    await type(en.suppliers.contact, 'Jane');
    await type(en.suppliers.phone, '0788000001');
    await press(en.common.create);
    expect(await screen.findByText('New Supplies')).toBeTruthy();
    expect(writes(calls)[0].body).toMatchObject({ company_name: 'New Supplies', contact_person: 'Jane', phone: '0788000001' });
  });
});

describe('new product', () => {
  beforeEach(() => {
    mockUser = users.admin;
    mockParams = { id: 'new' };
  });

  it('requires category, both names, unit and price, and sends trimmed values', async () => {
    const calls = fakeApi([
      ['GET', '/categories', { json: [{ id: 'cat-1', name_en: 'Electrical', name_rw: 'Amashanyarazi', description: null, is_active: true }] }],
      ['POST', '/products', { status: 201, json: { id: 'p-new' } }],
    ]);
    await renderScreen(<ProductScreen />);
    await press(en.common.create);
    expect((await screen.findAllByText(en.common.required)).length).toBe(5);
    expect(writes(calls)).toEqual([]);

    await pick(en.products.category, 'Electrical');
    await type(en.products.nameEn, ' Cable ');
    await type(en.products.nameRw, 'Umugozi');
    await type(en.products.unit, 'm');
    await type(en.products.price, '12x');
    expect(screen.getByText(en.errors.invalid_price)).toBeTruthy();
    await press(en.common.create);
    expect(writes(calls)).toEqual([]);
    await type(en.products.price, '1500');
    await press(en.common.create);
    await waitFor(() => expect(mockRouter.dismissTo).toHaveBeenCalledWith('/products?view=p-new'));
    expect(writes(calls)[0].body).toEqual({
      category_id: 'cat-1',
      name_en: 'Cable',
      name_rw: 'Umugozi',
      description: null,
      unit: 'm',
      min_stock: '0',
      price: '1500',
    });
  });

  const createWithPicture = async (upload: { status: number; json?: unknown }) => {
    const calls = fakeApi([
      ['GET', '/categories', { json: [{ id: 'cat-1', name_en: 'Electrical', name_rw: 'Amashanyarazi', description: null, is_active: true }] }],
      ['GET', 'file://cable.png', {}],
      ['POST', '/products', { status: 201, json: { id: 'p-new' } }],
      ['PUT', '/products/p-new/image', upload],
    ]);
    await renderScreen(<ProductScreen />);
    await press(en.products.addImage);
    await screen.findByText(en.products.replaceImage);
    await pick(en.products.category, 'Electrical');
    await type(en.products.nameEn, 'Cable');
    await type(en.products.nameRw, 'Umugozi');
    await type(en.products.unit, 'm');
    await type(en.products.price, '1500');
    await press(en.common.create);
    return calls;
  };

  it('uploads the chosen picture after creating the product', async () => {
    const calls = await createWithPicture({ status: 204 });
    await waitFor(() => expect(mockRouter.dismissTo).toHaveBeenCalledWith('/products?view=p-new'));
    expect(writes(calls).map((c) => `${c.method} ${c.path}`)).toEqual(['POST /products', 'PUT /products/p-new/image']);
  });

  it('opens the created product when its picture is refused', async () => {
    const calls = await createWithPicture({ status: 422, json: { error: { code: 'invalid_image', message: 'x' } } });
    await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/products/p-new?image=failed'));
    expect(mockRouter.dismissTo).not.toHaveBeenCalled();
    expect(writes(calls).filter((c) => c.method === 'POST')).toHaveLength(1);
  });
});
