/// <reference types="jest" />
import { navFor, navGroups, phoneTabs } from '../nav';

const routes = (items: { route: string }[]) => items.map((i) => i.route);

describe('navigation by role', () => {
  it('shows admin-only sections to admins only', () => {
    for (const route of ['purchases', 'suppliers', 'discounts', 'users', 'setup', 'audit', 'activity']) {
      expect(routes(navFor('ADMIN'))).toContain(route);
      expect(routes(navFor('STORE_MANAGER'))).not.toContain(route);
    }
  });

  it('gives marketers and customers only their screens', () => {
    expect(routes(navFor('MARKETER'))).toEqual(['dashboard', 'proformas', 'quote-requests', 'customers', 'products', 'settings']);
    expect(routes(navFor('CUSTOMER'))).toEqual(['dashboard', 'invoices', 'settings']);
  });

  it('groups the sidebar without losing a screen', () => {
    expect(routes(navGroups('ADMIN'))).toEqual(['dashboard', 'sales', 'payments', 'customers', 'products', 'stock', 'purchases', 'expenses', 'reports', 'settings']);
    for (const role of ['ADMIN', 'STORE_MANAGER', 'MARKETER', 'CUSTOMER'] as const) {
      expect(routes(navGroups(role).flatMap((g) => g.items)).sort()).toEqual(routes(navFor(role)).sort());
    }
    expect(routes(navGroups('MARKETER').find((g) => g.route === 'proformas')!.items)).toEqual(['proformas', 'quote-requests']);
  });

  it('puts the rest behind More on phones', () => {
    const admin = phoneTabs('ADMIN');
    expect(routes(admin.tabs)).toEqual(['dashboard', 'sales', 'customers', 'stock']);
    expect(routes(admin.more)).toEqual(['payments', 'products', 'purchases', 'expenses', 'reports', 'settings']);
    expect(phoneTabs('MARKETER').more).toEqual([]);
  });
});
