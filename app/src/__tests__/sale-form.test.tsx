/// <reference types="jest" />
import { fireEvent, screen, waitFor } from '@testing-library/react-native';

import type { Me } from '../api/client';
import NewSaleScreen from '../../app/(app)/sales/new';
import { alice, en, fakeApi, page, pick, press, renderScreen, socket, stores, type, users, writes } from '../testing/harness';

const mockRouter = { replace: jest.fn(), back: jest.fn(), push: jest.fn(), canGoBack: () => false };
let mockUser: Me = users.manager;
jest.mock('expo-router', () => ({ useRouter: () => mockRouter, useLocalSearchParams: () => ({}) }));
jest.mock('../auth/AuthProvider', () => ({ useUser: () => mockUser }));
jest.mock('expo-crypto', () => ({ randomUUID: () => 'idem-key-0001' }));

function api() {
  return fakeApi([
    ['GET', '/customers', { json: page([alice]) }],
    ['GET', '/products', { json: page([socket]) }],
    ['GET', '/stores', { json: stores }],
    ['POST', '/sales', { status: 201, json: { id: 'sale-9' } }],
  ]);
}

beforeEach(() => {
  mockUser = users.manager;
  mockRouter.replace.mockClear();
});

it('needs a customer and at least one product', async () => {
  const calls = api();
  await renderScreen(<NewSaleScreen />);
  await press(en.sales.saveDraft);
  expect(await screen.findByText(en.errors.customer_required)).toBeTruthy();
  expect(screen.getByText(en.errors.sale_empty)).toBeTruthy();
  expect(writes(calls)).toEqual([]);
});

it('rejects a zero quantity, then saves a draft in the manager’s own store', async () => {
  const calls = api();
  await renderScreen(<NewSaleScreen />);
  await pick(en.sales.customer, 'Uwase Builders · Alice Uwase');
  await pick(en.sales.addItem, 'Socket');
  await type(`${en.common.qty} (pc)`, '0');
  await press(en.sales.saveDraft);
  expect(await screen.findByText(en.errors.invalid_quantity)).toBeTruthy();
  expect(writes(calls)).toEqual([]);

  await type(`${en.common.qty} (pc)`, '2,5');
  await press(en.sales.saveDraft);
  await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/sales/sale-9'));
  expect(writes(calls)[0].body).toEqual({
    customer_id: alice.id,
    notes: null,
    items: [{ product_id: socket.id, qty: '2.5' }],
  });
});

it('creates a new customer inline only when name and phone are filled', async () => {
  const calls = api();
  await renderScreen(<NewSaleScreen />);
  await fireEvent.press(screen.getByText(en.sales.newCustomer));
  await pick(en.sales.addItem, 'Socket');
  await press(en.sales.saveDraft);
  expect(writes(calls)).toEqual([]);
  await type(en.customers.fullName, '  Bob Kamali ');
  await type(en.customers.phone, '0788999000');
  await press(en.sales.saveDraft);
  await waitFor(() => expect(writes(calls)).toHaveLength(1));
  expect(writes(calls)[0].body).toMatchObject({
    new_customer: { full_name: 'Bob Kamali', phone: '0788999000' },
    items: [{ product_id: socket.id, qty: '1' }],
  });
});

it('makes an admin pick the store and sends it', async () => {
  mockUser = users.admin;
  const calls = api();
  await renderScreen(<NewSaleScreen />);
  await pick(en.sales.customer, 'Uwase Builders · Alice Uwase');
  await pick(en.sales.addItem, 'Socket');
  await press(en.sales.saveDraft);
  expect(await screen.findByText(en.common.required)).toBeTruthy();
  expect(writes(calls)).toEqual([]);
  await fireEvent.press(await screen.findByText('Musanze'));
  await press(en.sales.saveDraft);
  await waitFor(() => expect(writes(calls)).toHaveLength(1));
  expect(writes(calls)[0].body).toMatchObject({ store_id: 'store-br' });
});
