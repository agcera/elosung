import type { Role } from './api/client';
import type { Dictionary } from './i18n/en';
import type { IconName } from './ui/icons';

/** Route names inside `app/(app)/` (a folder with its own `_layout` counts as one route). */
export type RouteName =
  | 'dashboard'
  | 'sales'
  | 'proformas'
  | 'invoices'
  | 'products'
  | 'stock'
  | 'transfers'
  | 'purchases'
  | 'suppliers'
  | 'customers'
  | 'payments'
  | 'expenses'
  | 'discounts'
  | 'reports'
  | 'users'
  | 'setup'
  | 'audit'
  | 'activity'
  | 'quote-requests'
  | 'settings'
  | 'more';

export type NavItem = {
  route: RouteName;
  href: `/${string}`;
  icon: IconName;
  label: (t: Dictionary) => string;
  roles: Role[];
  /** Shown in the phone tab bar (for every role, or only the roles listed); the rest are listed on the "More" tab. */
  tab?: boolean | Role[];
  /** The route this one is filed under: one sidebar entry, with a tab per route on its screens. */
  group?: RouteName;
};

/** One sidebar entry: its first route the role may open, and every route filed with it. */
export type NavGroup = NavItem & { items: NavItem[] };

const ALL: Role[] = ['ADMIN', 'STORE_MANAGER', 'MARKETER', 'CUSTOMER'];
const SELLERS: Role[] = ['ADMIN', 'STORE_MANAGER'];
const ADMIN: Role[] = ['ADMIN'];
const STAFF: Role[] = ['ADMIN', 'STORE_MANAGER', 'MARKETER'];

/** One list drives the phone tab bar, the "More" tab and the tablet/desktop sidebar. Roles mirror the API's checks. */
export const NAV: NavItem[] = [
  { route: 'dashboard', href: '/dashboard', icon: 'dashboard', label: (t) => t.nav.dashboard, roles: ALL, tab: true },
  { route: 'sales', href: '/sales', icon: 'sales', label: (t) => t.nav.sales, roles: SELLERS, tab: true },
  { route: 'invoices', href: '/invoices', icon: 'sales', label: (t) => t.nav.invoices, roles: ['CUSTOMER'], tab: true },
  { route: 'proformas', href: '/proformas', icon: 'proformas', label: (t) => t.nav.proformas, roles: STAFF, tab: ['MARKETER'], group: 'sales' },
  { route: 'quote-requests', href: '/quote-requests', icon: 'proformas', label: (t) => t.nav.quoteRequests, roles: ['ADMIN', 'MARKETER'], group: 'sales' },
  { route: 'discounts', href: '/discounts', icon: 'discounts', label: (t) => t.nav.discounts, roles: ADMIN, group: 'sales' },
  { route: 'payments', href: '/payments', icon: 'payments', label: (t) => t.nav.payments, roles: SELLERS },
  { route: 'customers', href: '/customers', icon: 'customers', label: (t) => t.nav.customers, roles: STAFF, tab: true },
  { route: 'products', href: '/products', icon: 'products', label: (t) => t.nav.products, roles: STAFF, tab: ['MARKETER'] },
  { route: 'stock', href: '/stock', icon: 'stock', label: (t) => t.nav.stock, roles: SELLERS, tab: true },
  { route: 'transfers', href: '/transfers', icon: 'transfers', label: (t) => t.nav.transfers, roles: SELLERS, group: 'stock' },
  { route: 'purchases', href: '/purchases', icon: 'purchases', label: (t) => t.nav.purchases, roles: ADMIN },
  { route: 'suppliers', href: '/suppliers', icon: 'suppliers', label: (t) => t.nav.suppliers, roles: ADMIN, group: 'purchases' },
  { route: 'expenses', href: '/expenses', icon: 'expenses', label: (t) => t.nav.expenses, roles: SELLERS },
  { route: 'reports', href: '/reports', icon: 'reports', label: (t) => t.nav.reports, roles: SELLERS },
  { route: 'settings', href: '/settings', icon: 'settings', label: (t) => t.nav.settings, roles: ALL },
  { route: 'users', href: '/users', icon: 'users', label: (t) => t.nav.users, roles: ADMIN, group: 'settings' },
  { route: 'setup', href: '/setup', icon: 'setup', label: (t) => t.nav.setup, roles: ADMIN, group: 'settings' },
  { route: 'audit', href: '/audit', icon: 'audit', label: (t) => t.nav.audit, roles: ADMIN, group: 'settings' },
  { route: 'activity', href: '/activity', icon: 'eye', label: (t) => t.nav.activity, roles: ADMIN, group: 'settings' },
];

export const navFor = (role: Role) => NAV.filter((n) => n.roles.includes(role));

const groupOf = (n: NavItem) => n.group ?? n.route;

export function navGroups(role: Role): NavGroup[] {
  const groups: NavGroup[] = [];
  for (const item of navFor(role)) {
    const group = groups.find((g) => groupOf(g) === groupOf(item));
    if (group) group.items.push(item);
    else groups.push({ ...item, items: [item] });
  }
  return groups;
}

/** Phone tabs: the role's tab entries, then "More" when other entries remain, else Settings. */
export function phoneTabs(role: Role): { tabs: NavGroup[]; more: NavGroup[] } {
  const items = navGroups(role);
  const isTab = (n: NavItem) => n.tab === true || (Array.isArray(n.tab) && n.tab.includes(role));
  const tabs = items.filter(isTab);
  const rest = items.filter((n) => !isTab(n));
  if (rest.length <= 1) return { tabs: [...tabs, ...rest], more: [] };
  return { tabs, more: rest };
}

export const MORE: NavGroup = { route: 'more', href: '/more', icon: 'more', label: (t) => t.nav.more, roles: ALL, items: [] };
