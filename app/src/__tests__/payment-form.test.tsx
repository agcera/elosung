/// <reference types="jest" />
import { fireEvent, screen, waitFor } from '@testing-library/react-native';

import type { Me } from '../api/client';
import NewPaymentScreen from '../../app/(app)/payments/new';
import { alice, en, fakeApi, page, pick, press, renderScreen, stores, type, users, writes } from '../testing/harness';

const mockRouter = { replace: jest.fn(), back: jest.fn(), push: jest.fn(), canGoBack: () => false };
let mockUser: Me = users.manager;
jest.mock('expo-router', () => ({ useRouter: () => mockRouter, useLocalSearchParams: () => ({}) }));
jest.mock('../auth/AuthProvider', () => ({ useUser: () => mockUser }));
jest.mock('expo-crypto', () => ({ randomUUID: () => 'idem-key-0001' }));

const statement = {
  customer_id: alice.id,
  debt: '9000',
  invoices: [
    { sale_id: 'sale-1', number: 'INV-2026-000001', posted_at: '2026-12-01T09:00:00Z', total: '6000', paid: '0', balance: '6000' },
    { sale_id: 'sale-2', number: 'INV-2026-000002', posted_at: '2026-12-02T09:00:00Z', total: '3000', paid: '0', balance: '3000' },
  ],
};

function api() {
  return fakeApi([
    ['GET', '/customers', { json: page([alice]) }],
    ['GET', `/customers/${alice.id}/statement`, { json: statement }],
    ['GET', '/stores', { json: stores }],
    ['POST', '/payments', { status: 201, json: { id: 'pay-1' } }],
  ]);
}

beforeEach(() => {
  mockUser = users.manager;
  mockRouter.replace.mockClear();
});

it('blocks saving without a customer or a positive amount', async () => {
  const calls = api();
  await renderScreen(<NewPaymentScreen />);
  await press(en.common.save);
  expect(await screen.findByText(en.errors.customer_required)).toBeTruthy();
  await type(en.common.amount, '0');
  await press(en.common.save);
  expect(screen.getByText(en.errors.invalid_amount)).toBeTruthy();
  expect(writes(calls)).toEqual([]);
});

it('warns about overpayment and posts a cash payment once with an idempotency key', async () => {
  const calls = api();
  await renderScreen(<NewPaymentScreen />);
  await pick(en.sales.customer, 'Uwase Builders · Alice Uwase');
  expect(await screen.findByText('9,000')).toBeTruthy();
  await type(en.common.amount, '9500');
  expect(screen.getByText(en.errors.overpayment)).toBeTruthy();
  await type(en.common.amount, '5000,50');
  await press(en.common.save);
  await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/payments/pay-1'));
  const [post] = writes(calls);
  expect(post.path).toBe('/payments');
  expect(post.headers['idempotency-key']).toBe('idem-key-0001');
  expect(post.body).toEqual({ customer_id: alice.id, amount: '5000.50', method: 'CASH', external_ref: null, notes: null });
});

it('needs manual allocations to add up to the amount', async () => {
  const calls = api();
  await renderScreen(<NewPaymentScreen />);
  await pick(en.sales.customer, 'Uwase Builders · Alice Uwase');
  await type(en.common.amount, '7000');
  await fireEvent.press(await screen.findByRole('checkbox', { name: new RegExp(en.payments.autoAllocate) }));
  const [first, second] = await screen.findAllByLabelText(/INV-2026-00000/);
  await fireEvent.changeText(first, '6000');
  await press(en.common.save);
  expect(writes(calls)).toEqual([]);
  await fireEvent.changeText(second, '1000');
  await press(en.common.save);
  await waitFor(() => expect(writes(calls)).toHaveLength(1));
  expect(writes(calls)[0].body).toMatchObject({
    amount: '7000',
    allocations: [
      { sale_id: 'sale-1', amount: '6000' },
      { sale_id: 'sale-2', amount: '1000' },
    ],
  });
});

it('makes an admin choose the store the money came into', async () => {
  mockUser = users.admin;
  const calls = api();
  await renderScreen(<NewPaymentScreen />);
  await pick(en.sales.customer, 'Uwase Builders · Alice Uwase');
  await type(en.common.amount, '1000');
  await press(en.common.save);
  expect(await screen.findByText(en.common.required)).toBeTruthy();
  expect(writes(calls)).toEqual([]);
});
