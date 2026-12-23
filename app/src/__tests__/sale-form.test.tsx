/// <reference types="jest" />
import { fireEvent, screen, waitFor } from '@testing-library/react-native';

import type { Me } from '../api/client';
import NewSaleScreen from '../../app/(app)/sales/new';
import { alice, en, fakeApi, page, pick, pickDate, press, renderScreen, socket, stores, type, users, writes } from '../testing/harness';
import { today } from '../ui/form';

const mockRouter = { replace: jest.fn(), back: jest.fn(), push: jest.fn(), canGoBack: () => false };
let mockUser: Me = users.manager;
jest.mock('expo-router', () => ({ useRouter: () => mockRouter, useLocalSearchParams: () => ({}) }));
jest.mock('../auth/AuthProvider', () => ({ useUser: () => mockUser }));
jest.mock('expo-crypto', () => ({ randomUUID: () => 'idem-key-0001' }));

function api(post: { status?: number; json?: unknown } = { json: { id: 'sale-9' } }) {
  return fakeApi([
    ['GET', '/customers', { json: page([alice]) }],
    ['GET', '/products', { json: page([socket]) }],
    ['GET', `/products/${socket.id}`, { json: socket }],
    ['GET', '/stores', { json: stores }],
    ['POST', '/sales', { status: 201, json: { id: 'sale-9' } }],
    ['POST', '/sales/sale-9/post', post],
  ]);
}

async function fillSale(quantity: string) {
  await pick(en.sales.customer, 'Uwase Builders · Alice Uwase');
  await pick(en.sales.addItem, 'Socket');
  await type(`${en.common.qty} (pc)`, quantity);
}

it('creates the invoice with two payment methods and the date the rest is due', async () => {
  const calls = api();
  await renderScreen(<NewSaleScreen />);
  await fillSale('4');
  expect(screen.getAllByText('12,000').length).toBeGreaterThan(0);
  await type(en.common.amount, '5000');
  await press(en.payments.addMethod);
  const [, second] = screen.getAllByLabelText(en.common.amount);
  await fireEvent.changeText(second, '3000');
  await press(en.sales.createAndPost);
  expect(await screen.findByText(en.errors.due_date_required)).toBeTruthy();
  expect(writes(calls)).toEqual([]);

  const due = today(7);
  await pickDate(en.payments.dueDate, due);
  await press(en.sales.createAndPost);
  await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/sales/sale-9'));
  const [draft, post] = writes(calls);
  expect(draft.body).toMatchObject({ customer_id: alice.id, items: [{ product_id: socket.id, qty: '4' }] });
  expect(post.path).toBe('/sales/sale-9/post');
  expect(post.headers['idempotency-key']).toBe('idem-key-0001');
  expect(post.body).toEqual({
    accept_quote_price_changes: false,
    payments: [
      { method: 'CASH', amount: '5000' },
      { method: 'MOBILE_MONEY', amount: '3000' },
    ],
    installments: [{ due_date: due, amount: '4000' }],
  });
});

it('asks for no date when paid in full, and refuses more than is owed', async () => {
  const calls = api();
  await renderScreen(<NewSaleScreen />);
  await fillSale('2');
  await type(en.common.amount, '7000');
  await press(en.sales.createAndPost);
  expect(writes(calls)).toEqual([]);
  await type(en.common.amount, '6000');
  expect(screen.queryByLabelText(en.payments.dueDate)).toBeNull();
  await press(en.sales.createAndPost);
  await waitFor(() => expect(writes(calls)).toHaveLength(2));
  expect(writes(calls)[1].body).toMatchObject({ payments: [{ method: 'CASH', amount: '6000' }], installments: [] });
});

it('needs installments that add up to the debt', async () => {
  const calls = api();
  await renderScreen(<NewSaleScreen />);
  await fillSale('2');
  await fireEvent.press(screen.getByRole('radio', { name: en.payments.installments }));
  const amounts = () => screen.getAllByLabelText(en.common.amount);
  await fireEvent.changeText(amounts()[1], '2000');
  await press(en.payments.addInstallment);
  expect(amounts()[2].props.value).toBe('4000');
  const at = async (i: number, value: string) => {
    const [y, m, d] = value.split('-').map(Number);
    await fireEvent(screen.getAllByLabelText(en.payments.dueDate)[i], 'onChange', {
      type: 'set',
      nativeEvent: { timestamp: new Date(y, m - 1, d).getTime(), utcOffset: 0 },
    });
  };
  await at(0, today(7));
  await at(1, today(7));
  await press(en.sales.createAndPost);
  expect(writes(calls)).toEqual([]);
  await at(1, today(14));
  await press(en.sales.createAndPost);
  await waitFor(() => expect(writes(calls)).toHaveLength(2));
  expect(writes(calls)[1].body).toMatchObject({
    payments: [],
    installments: [
      { due_date: today(7), amount: '2000' },
      { due_date: today(14), amount: '4000' },
    ],
  });
});

it('opens the saved draft with the reason when the invoice is refused', async () => {
  api({ status: 409, json: { error: { code: 'insufficient_stock', message: 'x' } } });
  await renderScreen(<NewSaleScreen />);
  await fillSale('1');
  await type(en.common.amount, '3000');
  await press(en.sales.createAndPost);
  await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/sales/sale-9?post_failed=insufficient_stock'));
});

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
  await pick(en.common.store, 'Musanze');
  await press(en.sales.saveDraft);
  await waitFor(() => expect(writes(calls)).toHaveLength(1));
  expect(writes(calls)[0].body).toMatchObject({ store_id: 'store-br' });
});
