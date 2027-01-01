// Response shapes of the API (backend/api/src). Decimals arrive as strings.

import type { Language } from '../i18n';
import type { Role } from './client';

export type Dec = string;

export type Page<T> = { items: T[]; page: number; per_page: number; total: number };

export type Store = {
  id: string;
  code: string;
  name: string;
  location: string;
  phone: string | null;
  store_type: 'MAIN' | 'BRANCH';
  is_active: boolean;
};

export type Category = { id: string; name_en: string; name_rw: string; description: string | null; is_active: boolean };

export type Product = {
  id: string;
  category_id: string;
  name_en: string;
  name_rw: string;
  description: string | null;
  unit: string;
  image_key: string | null;
  min_stock: Dec;
  is_active: boolean;
  current_price: Dec | null;
  quantity: Dec;
  low_stock: boolean;
};

export type Price = { id: string; price: Dec; valid_from: string; valid_to: string | null; set_by: string };

export type Supplier = {
  id: string;
  company_name: string;
  contact_person: string;
  phone: string;
  email: string | null;
  tin: string | null;
  location: string | null;
  is_active: boolean;
};

export type PurchaseSummary = {
  id: string;
  number: string | null;
  supplier_id: string;
  supplier_name: string;
  purchase_date: string;
  store_id: string;
  status: 'DRAFT' | 'POSTED' | 'REVERSED';
  notes: string | null;
  total_cost: Dec;
  posted_at: string | null;
};

export type Batch = {
  id: string;
  product_id: string;
  product_name_en: string;
  product_name_rw: string;
  qty_received: Dec;
  unit_cost: Dec;
  extra_unit_cost: Dec;
  landed_unit_cost: Dec;
};

/** Why the server would refuse a reversal right now. */
export type ReversalBlock = 'stock_used' | null;

export type Purchase = PurchaseSummary & { items: Batch[]; reversal_block: ReversalBlock };

export type TransferSummary = {
  id: string;
  number: string;
  from_store_id: string;
  from_store_name: string;
  from_main: boolean;
  to_store_id: string;
  to_store_name: string;
  to_main: boolean;
  status: 'POSTED' | 'REVERSED';
  notes: string | null;
  created_by: string;
  posted_at: string;
  reversed_at: string | null;
  reversal_reason: string | null;
  total_qty: Dec;
};

export type Transfer = TransferSummary & {
  items: { batch_id: string; purchase_number: string; product_id: string; product_name_en: string; product_name_rw: string; qty: Dec }[];
  reversal_block: ReversalBlock;
};

export type StockRow = {
  store_id: string;
  store_name: string;
  product_id: string;
  product_name_en: string;
  product_name_rw: string;
  unit: string;
  quantity: Dec;
  min_stock: Dec;
  low_stock: boolean;
};

export type BatchStock = {
  store_id: string;
  store_name: string;
  batch_id: string;
  purchase_number: string;
  product_id: string;
  product_name_en: string;
  product_name_rw: string;
  quantity: Dec;
  received_at: string;
  landed_unit_cost: Dec | null;
};

export type Movement = {
  id: number;
  store_id: string;
  store_name: string;
  batch_id: string;
  purchase_number: string;
  product_id: string;
  product_name_en: string;
  product_name_rw: string;
  movement_type: string;
  qty_change: Dec;
  balance_after: Dec;
  ref_type: string;
  ref_id: string;
  ref_number: string | null;
  actor_id: string;
  actor_name: string;
  reason: string | null;
  created_at: string;
};

export type Customer = {
  id: string;
  full_name: string;
  company_name: string | null;
  phone: string;
  tin: string | null;
  location: string | null;
  email: string | null;
  is_active: boolean;
  login_status: string;
  created_at: string;
  /** Balance over every store; null for marketers. */
  debt: Dec | null;
};

export type SaleStatus = 'DRAFT' | 'POSTED' | 'REVERSED';

export type SaleSummary = {
  id: string;
  number: string | null;
  customer_id: string;
  customer_name: string;
  company_name: string | null;
  store_id: string;
  store_name: string;
  sold_by: string;
  sold_by_name: string;
  status: SaleStatus;
  revision: number;
  subtotal: Dec;
  discount_percent: Dec;
  discount_amount: Dec;
  total: Dec;
  notes: string | null;
  posted_at: string | null;
  created_at: string;
  paid: Dec | null;
  balance: Dec | null;
  payment_state: string | null;
};

export type SaleLine = {
  id: string;
  product_id: string;
  product_name_en: string;
  product_name_rw: string;
  unit: string;
  qty: Dec;
  price_id: string;
  unit_price: Dec;
  discount_amount: Dec;
  line_total: Dec;
  price_outdated: boolean;
  proforma_item_id: string | null;
  proforma_number: string | null;
  quoted_unit_price: Dec | null;
};

export type Discount = {
  id: string;
  sale_id: string;
  sale_revision: number;
  percent: Dec;
  reason: string;
  status: 'PENDING' | 'APPROVED' | 'REJECTED' | 'INVALIDATED';
  requested_by: string;
  requested_by_name: string;
  requested_at: string;
  decided_by: string | null;
  decided_at: string | null;
};

/** A date on which part of an invoice is to be paid. */
export type Installment = { due_date: string; amount: Dec; outstanding: Dec };

export type Sale = SaleSummary & {
  items: SaleLine[];
  discount_requests: Discount[];
  reversal_reason: string | null;
  /** What the customer owes for it: a draft with its approved discount, or the invoice total. */
  payable: Dec;
  installments: Installment[];
};

export type PaymentMethod = 'CASH' | 'BANK' | 'MOBILE_MONEY' | 'CHEQUE';

export type PaymentSummary = {
  id: string;
  number: string;
  customer_id: string;
  customer_name: string;
  store_id: string;
  store_name: string;
  amount: Dec;
  method: PaymentMethod;
  external_ref: string | null;
  paid_at: string;
  status: 'POSTED' | 'REVERSED';
  notes: string | null;
  recorded_by: string;
  recorded_by_name: string;
  created_at: string;
};

export type Payment = PaymentSummary & {
  allocations: { sale_id: string; invoice_number: string; amount: Dec }[];
  reversal_reason: string | null;
};

export type OpenInvoice = {
  sale_id: string;
  number: string;
  store_id: string;
  posted_at: string;
  total: Dec;
  paid: Dec;
  balance: Dec;
  payment_state: string;
  age_days: number;
  /** The earliest date with something still unpaid. */
  next_due: string | null;
};

export type Statement = { customer_id: string; debt: Dec; invoices: OpenInvoice[] };

export type ProformaStatus = 'PENDING' | 'PARTIALLY_CONVERTED' | 'CONVERTED' | 'EXPIRED' | 'CANCELLED';

export type ProformaSummary = {
  id: string;
  number: string;
  customer_id: string;
  customer_name: string;
  company_name: string | null;
  issued_by: string;
  issued_by_name: string;
  language: Language;
  issued_at: string;
  valid_until: string;
  cancelled_at: string | null;
  notes: string | null;
  status: ProformaStatus;
  total: Dec;
};

export type ProformaLine = {
  id: string;
  product_id: string;
  product_name_en: string;
  product_name_rw: string;
  unit: string;
  qty: Dec;
  unit_price: Dec;
  line_total: Dec;
  available_qty_at_issue: Dec;
  shortage_at_issue: Dec;
  converted_qty: Dec;
  remaining_qty: Dec;
};

export type Proforma = ProformaSummary & {
  customer_phone: string;
  customer_tin: string | null;
  customer_location: string | null;
  customer_email: string | null;
  lines: ProformaLine[];
  /** Absent for marketers. */
  sales?: { id: string; number: string | null; status: SaleStatus; store_name: string; total: Dec; created_at: string }[];
};

export type DebtRow = {
  customer_id: string;
  full_name: string;
  company_name: string | null;
  phone: string;
  debt: Dec;
  overdue: Dec;
  open_invoices: number;
  oldest_open: string | null;
  next_due: string | null;
};

/** A payment date that is near, today or past. */
export type DueRow = {
  sale_id: string;
  number: string;
  customer_id: string;
  customer_name: string;
  company_name: string | null;
  phone: string;
  store_id: string;
  store_name: string;
  due_date: string;
  outstanding: Dec;
  /** Negative once the date has passed. */
  days_left: number;
};

export type SearchHit = {
  kind: 'sale' | 'proforma' | 'payment' | 'transfer' | 'purchase' | 'expense';
  id: string;
  number: string;
  detail: string | null;
  amount: Dec | null;
};

export type ExpenseCategory = { id: string; name_en: string; name_rw: string; is_active: boolean };

export type Expense = {
  id: string;
  number: string;
  store_id: string;
  store_name: string;
  category_id: string;
  category_en: string;
  category_rw: string;
  amount: Dec;
  expense_date: string;
  description: string;
  status: 'POSTED' | 'VOIDED';
  recorded_by: string;
  recorded_by_name: string;
  created_at: string;
  voided_at: string | null;
  void_reason: string | null;
};

export type ExpensePage = Page<Expense> & { posted_total: Dec };

export type User = {
  id: string;
  role: Role;
  full_name: string;
  email: string | null;
  username: string | null;
  phone: string | null;
  store_id: string | null;
  is_active: boolean;
  login_enabled: boolean;
  email_verified_at: string | null;
  last_login_at: string | null;
  created_at: string;
};

export type ReportColumn = { key: string; label_en: string; label_rw: string; kind: 'text' | 'money' | 'qty' | 'int' };

export type ReportData = {
  title: string;
  columns: ReportColumn[];
  rows: Record<string, string | number | null>[];
  totals: Record<string, string | number | null>;
};

export type AuditEntry = {
  id: number;
  occurred_at: string;
  actor_id: string | null;
  actor_name: string | null;
  action: 'INSERT' | 'UPDATE' | 'DELETE';
  table_name: string;
  row_id: string | null;
  old_values: Record<string, unknown> | null;
  new_values: Record<string, unknown> | null;
  ip_address: string | null;
};

export type OnlineVisit = {
  id: string;
  user_id: string;
  full_name: string;
  role: Role;
  platform: 'web' | 'ios' | 'android';
  screen: string;
  ip_address: string | null;
  user_agent: string | null;
  started_at: string;
  last_seen_at: string;
};

export type ActivityNow = { online: OnlineVisit[]; users_today: number; users_7_days: number; users_30_days: number };

export type UsageBucket = { starts_at: string; users: number };

export type ActivityEntry = {
  id: number;
  occurred_at: string;
  user_id: string;
  full_name: string;
  kind: 'SCREEN' | 'REQUEST' | 'APP_ERROR';
  screen: string | null;
  detail: string | null;
  method: string | null;
  status: number | null;
  duration_ms: number | null;
  ip_address: string | null;
};

export type AppBuild = {
  version: string;
  build_number: string;
  /** Null once the file has been deleted. */
  download_url: string | null;
  finished_at: string;
};

export type BusinessSettings = {
  proforma_validity_days: number;
  company_phone: string;
  company_email: string;
  company_address: string;
  company_hours: string;
  tagline_en: string;
  tagline_rw: string;
  about_en: string;
  about_rw: string;
  show_prices: boolean;
};

export type PublicSite = {
  phone: string;
  email: string;
  address: string;
  hours: string;
  tagline_en: string;
  tagline_rw: string;
  about_en: string;
  about_rw: string;
  show_prices: boolean;
  categories: { id: string; name_en: string; name_rw: string }[];
};

export type PublicProduct = {
  id: string;
  category_id: string;
  category_en: string;
  category_rw: string;
  name_en: string;
  name_rw: string;
  description: string | null;
  unit: string;
  image_key: string | null;
  in_stock: boolean;
  price: Dec | null;
};

export type QuoteRequest = {
  id: string;
  name: string;
  phone: string;
  email: string | null;
  company: string | null;
  message: string | null;
  items: { product_id: string; name: string; qty: Dec }[];
  status: 'NEW' | 'HANDLED';
  handled_by_name: string | null;
  proforma_id: string | null;
  proforma_number: string | null;
  handled_at: string | null;
  created_at: string;
};
