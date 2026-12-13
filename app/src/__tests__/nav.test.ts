/// <reference types="jest" />
import { navFor, phoneTabs } from '../nav';

const routes = (items: { route: string }[]) => items.map((i) => i.route);

describe('navigation by role', () => {
  it('shows admin-only sections to admins only', () => {
    for (const route of ['purchases', 'suppliers', 'discounts', 'users', 'setup', 'audit']) {
      expect(routes(navFor('ADMIN'))).toContain(route);
      expect(routes(navFor('STORE_MANAGER'))).not.toContain(route);
    }
  });

  it('gives marketers and customers only their screens', () => {
    expect(routes(navFor('MARKETER'))).toEqual(['dashboard', 'proformas', 'customers', 'products', 'quote-requests', 'settings']);
    expect(routes(navFor('CUSTOMER'))).toEqual(['dashboard', 'invoices', 'settings']);
  });

  it('puts the rest behind More on phones', () => {
    const admin = phoneTabs('ADMIN');
    expect(routes(admin.tabs)).toEqual(['dashboard', 'sales', 'customers', 'stock']);
    expect(routes(admin.more)).toContain('audit');
    expect(routes(admin.more)).toContain('quote-requests');
    expect(phoneTabs('MARKETER').more).toEqual([]);
  });
});
