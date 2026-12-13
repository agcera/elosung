/// <reference types="jest" />
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen } from '@testing-library/react-native';
import type { ReactNode } from 'react';

import type { Me } from '../api/client';
import { I18nProvider } from '../i18n';

export { en } from '../i18n/en';

export const users: Record<'admin' | 'manager' | 'marketer', Me> = {
  admin: { id: 'u-admin', role: 'ADMIN', full_name: 'Ada Admin', store_id: null } as unknown as Me,
  manager: { id: 'u-mgr', role: 'STORE_MANAGER', full_name: 'Max Manager', store_id: 'store-br' } as unknown as Me,
  marketer: { id: 'u-mkt', role: 'MARKETER', full_name: 'Mia Marketer', store_id: null } as unknown as Me,
};

export const alice = {
  id: 'c-alice', full_name: 'Alice Uwase', company_name: 'Uwase Builders', phone: '0788111222', tin: null,
  location: null, email: null, is_active: true, login_status: 'NONE', created_at: '2026-12-01T08:00:00Z',
};

export const socket = {
  id: 'p-socket', category_id: 'cat-1', sku: 'SOCK-1', barcode: null, name_en: 'Socket', name_rw: 'Soketi',
  description: null, brand: null, unit: 'pc', image_key: null, min_stock: '2', is_active: true,
  current_price: '3000', quantity: '10', low_stock: false,
};

export const supplier = {
  id: 's-1', company_name: 'Supply Co', contact_person: 'Sam', phone: '0788000000', email: null, tin: null,
  location: null, is_active: true,
};

export const stores = [
  { id: 'store-main', code: 'MAIN', name: 'Main', location: 'Kigali', phone: null, store_type: 'MAIN', is_active: true },
  { id: 'store-br', code: 'BR1', name: 'Musanze', location: 'Musanze', phone: null, store_type: 'BRANCH', is_active: true },
];

export type Call ={ method: string; path: string; body: unknown; headers: Record<string, string> };
type Reply = { status?: number; json?: unknown };
type Route = [method: string, path: string | RegExp, reply: Reply | ((call: Call) => Reply)];

/** Replaces `fetch` with a route table; unmatched requests fail the test. Returns the call log. */
export function fakeApi(routes: Route[]): Call[] {
  const calls: Call[] = [];
  globalThis.fetch = jest.fn(async (url: string, init: RequestInit = {}) => {
    const path = String(url).replace(/^.*\/api\/v1/, '');
    const headers: Record<string, string> = {};
    new Headers(init.headers).forEach((v, k) => (headers[k] = v));
    const call: Call = {
      method: init.method ?? 'GET',
      path,
      body: typeof init.body === 'string' ? JSON.parse(init.body) : undefined,
      headers,
    };
    calls.push(call);
    const hit = routes.find(([m, p]) => m === call.method && (typeof p === 'string' ? p === path.split('?')[0] : p.test(path)));
    if (!hit) throw new Error(`unexpected request ${call.method} ${path}`);
    const reply = typeof hit[2] === 'function' ? hit[2](call) : hit[2];
    const status = reply.status ?? 200;
    return {
      ok: status < 400,
      status,
      text: async () => (reply.json === undefined ? '' : JSON.stringify(reply.json)),
      arrayBuffer: async () => new ArrayBuffer(0),
      blob: async () => new Blob([reply.json === undefined ? '' : String(reply.json)], { type: 'application/pdf' }),
    } as Response;
  }) as unknown as typeof fetch;
  return calls;
}

export const writes = (calls: Call[]) => calls.filter((c) => c.method !== 'GET');

export function renderScreen(ui: ReactNode) {
  // gcTime Infinity schedules no cache timers, so jest can exit when the tests finish.
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Infinity }, mutations: { retry: false, gcTime: Infinity } },
  });
  return render(
    <QueryClientProvider client={client}>
      <I18nProvider>{ui}</I18nProvider>
    </QueryClientProvider>,
  );
}

export const page = <T,>(items: T[]) => ({ items, page: 1, per_page: 20, total: items.length });

/** Opens a PickField by its label and chooses the row with this title. */
export async function pick(label: string, rowTitle: string | RegExp) {
  await fireEvent.press(screen.getByRole('button', { name: label }));
  await fireEvent.press(await screen.findByText(rowTitle));
}

/** Chooses a YYYY-MM-DD date in the platform date picker labelled `label`. */
export async function pickDate(label: string, value: string) {
  const [y, m, d] = value.split('-').map(Number);
  const timestamp = new Date(y, m - 1, d).getTime();
  await fireEvent(screen.getByLabelText(label), 'onChange', { type: 'set', nativeEvent: { timestamp, utcOffset: 0 } });
}

export async function type(label: string, text: string) {
  await fireEvent.changeText(screen.getByLabelText(label), text);
}

export async function press(name: string) {
  await fireEvent.press(screen.getByRole('button', { name }));
}
