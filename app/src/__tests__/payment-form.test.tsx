/// <reference types="jest" />
import { fireEvent, screen, waitFor } from '@testing-library/react-native';

import type { Me } from '../api/client';
import NewPaymentScreen from '../../app/(app)/payments/new';
import { fill } from '../i18n';
import { alice, en, fakeApi, page, pick, pickDate, press, renderScreen, stores, type, users, writes } from '../testing/harness';
import { today } from '../ui/form';

const mockRouter = { replace: jest.fn(), back: jest.fn(), push: jest.fn(), canGoBack: () => false };
let mockUser: Me = users.manager;
jest.mock('expo-router', () => ({ useRouter: () => mockRouter, useLocalSearchParams: () => ({}) }));
jest.mock('../auth/AuthProvider', () => ({ useUser: () => mockUser }));
jest.mock('expo-crypto', () => ({ randomUUID: () => 'idem-key-0001' }));

const statement = {
  customer_id: alice.id,
  debt: '9000',
  invoices: [
    { sale_id: 'sale-1', number: 'INV-2026-000001', posted_at: '2026-12-01T09:00:00Z', total: '6000', paid: '0', balance: '6000', next_due: '2026-12-08' },
    { sale_id: 'sale-2', number: 'INV-2026-000002', posted_at: '2026-12-02T09:00:00Z', total: '3000', paid: '0', balance: '3000', next_due: '2026-12-09' },
  ],
};

function api(payments = [{ id: 'pay-1' }]) {
  return fakeApi([
    ['GET', '/customers', { json: page([alice]) }],
    ['GET', `/customers/${alice.id}/statement`, { json: statement }],
    ['GET', '/stores', { json: stores }],
    ['POST', '/payments', { status: 201, json: { payments, remaining: '0' } }],
  ]);
}

const pickAlice = async () => {
  await pick(en.sales.customer, 'Uwase Builders · Alice Uwase');
  await screen.findByText(en.payments.toPay);
};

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

it('refuses overpayment, needs a date for the rest, and posts once with an idempotency key', async () => {
  const calls = api();
  await renderScreen(<NewPaymentScreen />);
  await pickAlice();
  await type(en.common.amount, '9500');
  expect(screen.getByText(fill(en.payments.tooMuch, { amount: '500' }))).toBeTruthy();
  await press(en.common.save);
  expect(writes(calls)).toEqual([]);

  await type(en.common.amount, '5000,50');
  await press(en.common.save);
  expect(await screen.findByText(en.errors.due_date_required)).toBeTruthy();
  expect(writes(calls)).toEqual([]);

  await pickDate(en.payments.dueDate, today(10));
  await press(en.common.save);
  await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/payments/pay-1'));
  const [post] = writes(calls);
  expect(post.path).toBe('/payments');
  expect(post.headers['idempotency-key']).toBe('idem-key-0001');
  expect(post.body).toEqual({
    customer_id: alice.id,
    parts: [{ method: 'CASH', amount: '5000.50' }],
    installments: [{ due_date: today(10), amount: '3999.50' }],
    notes: null,
  });
});

it('pays the rest with a second method and needs no date', async () => {
  const calls = api([{ id: 'pay-1' }, { id: 'pay-2' }]);
  await renderScreen(<NewPaymentScreen />);
  await pickAlice();
  await type(en.common.amount, '4000');
  await press(en.payments.addMethod);
  const rest = screen.getAllByRole('button', { name: en.payments.payRest });
  await fireEvent.press(rest[1]);
  expect(screen.queryByLabelText(en.payments.dueDate)).toBeNull();
  await press(en.common.save);
  await waitFor(() => expect(mockRouter.replace).toHaveBeenCalledWith('/payments'));
  expect(writes(calls)[0].body).toMatchObject({
    parts: [
      { method: 'CASH', amount: '4000' },
      { method: 'MOBILE_MONEY', amount: '5000' },
    ],
    installments: [],
  });
});

it('needs manual allocations to add up to the amount', async () => {
  const calls = api();
  await renderScreen(<NewPaymentScreen />);
  await pickAlice();
  await type(en.common.amount, '7000');
  await pickDate(en.payments.dueDate, today(10));
  await fireEvent.press(await screen.findByRole('checkbox', { name: new RegExp(en.payments.autoAllocate) }));
  const [first, second] = await screen.findAllByLabelText(/INV-2026-00000/);
  await fireEvent.changeText(first, '6000');
  await press(en.common.save);
  expect(writes(calls)).toEqual([]);
  await fireEvent.changeText(second, '1000');
  await press(en.common.save);
  await waitFor(() => expect(writes(calls)).toHaveLength(1));
  expect(writes(calls)[0].body).toMatchObject({
    parts: [{ method: 'CASH', amount: '7000' }],
    allocations: [
      { sale_id: 'sale-1', amount: '6000' },
      { sale_id: 'sale-2', amount: '1000' },
    ],
  });
});

it('makes an admin choose the branch the money came into', async () => {
  mockUser = users.admin;
  const calls = api();
  await renderScreen(<NewPaymentScreen />);
  await pickAlice();
  await type(en.common.amount, '9000');
  await press(en.common.save);
  expect(await screen.findByText(en.common.required)).toBeTruthy();
  expect(writes(calls)).toEqual([]);
  await fireEvent.press(screen.getByRole('button', { name: en.common.store }));
  expect(await screen.findByText('Musanze')).toBeTruthy();
  expect(screen.queryByText('Main store')).toBeNull();
});
