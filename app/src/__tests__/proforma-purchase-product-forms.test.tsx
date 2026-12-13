/// <reference types="jest" />
import { screen, waitFor } from '@testing-library/react-native';

import type { Me } from '../api/client';
import ProductScreen from '../../app/(app)/products/[id]';
import NewProformaScreen from '../../app/(app)/proformas/new';
import NewPurchaseScreen from '../../app/(app)/purchases/new';
import { fill } from '../i18n';
import { alice, en, fakeApi, page, pick, pickDate, press, renderScreen, socket, supplier, type, users, writes } from '../testing/harness';

const mockRouter = { replace: jest.fn(), back: jest.fn(), push: jest.fn(), canGoBack: () => false };
let mockUser: Me = users.marketer;
let mockParams: Record<string, string> = {};
jest.mock('expo-router', () => ({ useRouter: () => mockRouter, useLocalSearchParams: () => mockParams }));
jest.mock('../auth/AuthProvider', () => ({ useUser: () => mockUser }));
jest.mock('expo-crypto', () => ({ randomUUID: () => 'idem-key-0001' }));

const opt = (label: string) => fill(en.common.optional, { label });

beforeEach(() => {
  mockRouter.replace.mockClear();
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
    await pickDate(en.purchases.arrivalDate, '2026-11-30');
    expect(screen.getByText(fill(en.common.dateTooEarly, { date: '2026-12-01' }))).toBeTruthy();
    await pickDate(en.purchases.arrivalDate, '2026-12-02');
    await pick(en.purchases.addItem, 'Socket');
    await press(en.common.save);
    expect(screen.getByText(en.errors.invalid_quantity)).toBeTruthy();
    expect(writes(calls)).toEqual([]);

    await type(`${en.common.qty} (pc)`, '20');
    await type(en.purchases.unitCost, '2000');
    await type(opt(en.purchases.extraCost), '500');
    expect(screen.getByText('40,500')).toBeTruthy();
    await press(en.common.save);
    await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/purchases/pur-1'));
    const [post] = writes(calls);
    expect(post.headers['idempotency-key']).toBe('idem-key-0001');
    expect(post.body).toMatchObject({
      supplier_id: supplier.id,
      purchase_date: '2026-12-01',
      arrival_date: '2026-12-02',
      items: [{ product_id: socket.id, qty: '20', unit_cost: '2000', extra_cost: '500' }],
    });
  });
});

describe('new product', () => {
  beforeEach(() => {
    mockUser = users.admin;
    mockParams = { id: 'new' };
  });

  it('requires category, SKU, both names and unit, and sends trimmed values', async () => {
    const calls = fakeApi([
      ['GET', '/categories', { json: [{ id: 'cat-1', name_en: 'Electrical', name_rw: 'Amashanyarazi', description: null, is_active: true }] }],
      ['POST', '/products', { status: 201, json: { id: 'p-new' } }],
    ]);
    await renderScreen(<ProductScreen />);
    await press(en.common.create);
    expect((await screen.findAllByText(en.common.required)).length).toBeGreaterThanOrEqual(4);
    expect(writes(calls)).toEqual([]);

    await pick(en.products.category, 'Electrical');
    await type(en.products.sku, ' CAB-2 ');
    await type(en.products.nameEn, 'Cable');
    await type(en.products.nameRw, 'Umugozi');
    await type(en.products.unit, 'm');
    await type(opt(en.products.price), '12x');
    expect(screen.getByText(en.common.invalidNumber)).toBeTruthy();
    await press(en.common.create);
    expect(writes(calls)).toEqual([]);
    await type(opt(en.products.price), '1500');
    await press(en.common.create);
    await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/products/p-new'));
    expect(writes(calls)[0].body).toEqual({
      category_id: 'cat-1',
      sku: 'CAB-2',
      barcode: null,
      name_en: 'Cable',
      name_rw: 'Umugozi',
      description: null,
      brand: null,
      unit: 'm',
      min_stock: '0',
      price: '1500',
    });
  });
});
