/// <reference types="jest" />
import { fireEvent, screen, waitFor } from '@testing-library/react-native';

import type { Me } from '../api/client';
import { Attachments, canSeeAttachments } from '../ui/Attachments';
import { en, fakeApi, press, renderScreen, users, writes } from '../testing/harness';

let mockUser: Me = users.manager;
jest.mock('../auth/AuthProvider', () => ({ useUser: () => mockUser }));
const mockPick = jest.fn();
jest.mock('expo-document-picker', () => ({ getDocumentAsync: (...a: unknown[]) => mockPick(...a) }));
jest.mock('../api/files', () => ({ saveFile: jest.fn(async () => undefined) }));
// The jest preset's Modal renders nothing, so the sheet is shown inline.
jest.mock('../ui/data', () => ({
  ...jest.requireActual('../ui/data'),
  Sheet: ({ visible, children }: { visible: boolean; children: React.ReactNode }) => (visible ? children : null),
}));

const bill = {
  id: 'att-1',
  file_name: 'bill.pdf',
  content_type: 'application/pdf',
  size_bytes: 2048,
  uploaded_by: 'u-admin',
  uploaded_by_name: 'Ada Admin',
  uploaded_at: '2026-12-10T09:00:00Z',
};

beforeEach(() => {
  mockUser = users.manager;
  mockPick.mockReset();
});

it('uploads the picked file with its name and type, and lists it', async () => {
  let listed = [] as (typeof bill)[];
  const calls = fakeApi([
    ['GET', '/sales/s-1/attachments', () => ({ json: listed })],
    ['GET', /^file:/, { json: '%PDF-1.7' }],
    ['POST', '/sales/s-1/attachments', () => {
      listed = [bill];
      return { status: 201, json: bill };
    }],
  ]);
  mockPick.mockResolvedValue({
    canceled: false,
    assets: [{ uri: 'file:///cache/bill.pdf', name: 'Supplier bill #4.pdf', mimeType: 'application/pdf', size: 8 }],
  });
  await renderScreen(<Attachments owner="sales" id="s-1" />);
  expect(await screen.findByText(en.attachments.empty)).toBeTruthy();
  await press(en.attachments.add);
  expect(await screen.findByText('bill.pdf')).toBeTruthy();
  const [post] = writes(calls);
  expect(post.path).toBe('/sales/s-1/attachments?file_name=Supplier%20bill%20%234.pdf');
  expect(post.headers['content-type']).toBe('application/pdf');
  expect(mockPick).toHaveBeenCalledWith(
    expect.objectContaining({ type: ['application/pdf', 'image/jpeg', 'image/png', 'image/webp'] }),
  );
});

it('hides removal from store managers', async () => {
  fakeApi([['GET', '/payments/p-1/attachments', { json: [bill] }]]);
  await renderScreen(<Attachments owner="payments" id="p-1" />);
  expect(await screen.findByText('bill.pdf')).toBeTruthy();
  expect(screen.queryByRole('button', { name: en.attachments.remove })).toBeNull();
});

it('lets an admin remove a file after confirming', async () => {
  mockUser = users.admin;
  const calls = fakeApi([
    ['GET', '/payments/p-1/attachments', { json: [bill] }],
    ['DELETE', '/attachments/att-1', { status: 204 }],
  ]);
  await renderScreen(<Attachments owner="payments" id="p-1" />);
  await screen.findByText('bill.pdf');
  await press(en.attachments.remove);
  expect(await screen.findByText(en.attachments.removeConfirm)).toBeTruthy();
  expect(writes(calls)).toEqual([]);
  const confirm = screen.getAllByRole('button', { name: en.attachments.remove });
  await fireEvent.press(confirm[confirm.length - 1]);
  await waitFor(() => expect(writes(calls).map((c) => `${c.method} ${c.path}`)).toEqual(['DELETE /attachments/att-1']));
});

it('shows attachments only to admins and managers of the document store', () => {
  expect(canSeeAttachments(users.admin, ['store-x'])).toBe(true);
  expect(canSeeAttachments(users.manager, ['store-br'])).toBe(true);
  expect(canSeeAttachments(users.manager, ['store-main'])).toBe(false);
  expect(canSeeAttachments(users.marketer, ['store-br'])).toBe(false);
});
