# Requirements checklist

Source: `Elusong_Master_Development_Prompt.docx` (the brief). Owner decisions in `.agents/plans/2026-12-12-elusong-implementation-plan.md` §1, §5b and §5c override it where noted.

Status: **Done** (evidence named), **Changed** (owner decision replaces the brief), **Open** (not built yet), **Owner** (needs owner accounts, keys or decisions).

Test files are under `backend/api/tests/`; "db" = `db_rules.rs`, "auth" = `auth_api.rs`, "stock" = `stock_api.rs`, "proforma" = `proforma_api.rs`, "sales" = `sales_api.rs`, "reports" = `reports_api.rs`, "checks" = `db_checks.rs` (every CHECK constraint), "triggers" = `db_triggers.rs` (every trigger error and append-only table), "roles" = `roles_api.rs` (every route × role).

## Stack and scope

| Requirement | Status | Evidence / note |
|---|---|---|
| Flutter web + Android admin APK | Changed | Expo (React Native) for web, Android and iOS, all roles (plan §1) |
| Rust, Axum, Tokio; PostgreSQL with SQLx migrations | Done | `backend/`, `backend/migrations/` |
| Docker Compose for local services | Done | `deploy/docker-compose.yml` (postgres, mailpit) |
| HTTPS reverse proxy | Done | Live: Cloudflare tunnel to Caddy, `deploy/ansible/templates/Caddyfile.j2`. Whole stack, not deployed: `deploy/Caddyfile`, `deploy/docker-compose.prod.yml` |
| RWF, Africa/Kigali, UTC timestamps, no float money | Done | `NUMERIC` columns, decimal strings in JSON |
| Gross profit only, no expense module | Changed | Expenses per store and net profit added (plan §5b); reports "profit" |

## Roles and access

| Requirement | Status | Evidence / note |
|---|---|---|
| Admin full visibility and administration | Done | auth `only_admin_manages_users`; stock `only_admin_edits_catalogue_but_staff_can_read_it` |
| Store manager: one store, no cost/profit | Changed / Done | Several managers per store (§5b); stock `manager_sees_only_their_store_and_no_costs`; reports `managers_see_only_their_store_and_no_cost` |
| Manager sees all customers' debts across stores | Done | reports `debts_are_aged_and_visible_to_every_manager` |
| Manager acknowledges incoming transfers | Changed | Transfers are one-step, admin only (§5b) |
| Marketer: own proformas, aggregate stock, no sales/payments/reports | Changed / Done | Admins, managers and marketers all issue and see every proforma (client review 2026-12-23); proforma `staff_issue_proformas_and_see_all_of_them`; sales `manager_posts_invoice_from_own_store_once` (marketer 403) |
| Marketer creates a customer only inside a proforma | Done | App: new proforma with a new customer (not run in a browser) |
| Customer is a user; login only with verified email; same record later | Done | proforma `customer_with_email_can_be_invited_and_sign_in`; auth `user_cannot_log_in_before_activation` |
| Customer sees only own invoices | Done | sales `customer_sees_own_invoices_and_pdf_renders` |
| Deny by default, actor from token, role DTOs | Done | auth `requests_without_a_token_are_rejected`; role checks in every handler |
| Deactivate rather than delete | Done | auth `deactivating_a_user_ends_their_sessions`; proforma `only_admin_deactivates_customers` |

## Data model

| Requirement | Status | Evidence / note |
|---|---|---|
| The brief's 23 tables | Changed | Own schema: `.agents/plans/2026-12-12-database-design.md` (owner review pending) |
| ERD in repository docs | Dropped | Owner decision |
| Non-overlapping price periods, one current price | Done | db `price_periods_cannot_overlap`; stock `new_price_closes_the_previous_period` |
| Append-only stock ledger reconciled with stock | Done | db `ledger_is_append_only`, `store_stock_cannot_be_edited_directly` |
| Audit log with credentials redacted | Done | db `audit_log_captures_direct_changes_and_is_append_only`, `audit_log_never_stores_password_hashes` |

## Stock, purchases, transfers

| Requirement | Status | Evidence / note |
|---|---|---|
| Receipt into main store, one batch per product per purchase, landed cost | Done | db `purchases_must_go_to_main_store`, `a_product_has_one_batch_per_purchase`, `landed_cost_includes_extra_cost`; stock `purchase_receives_into_main_with_number_and_landed_cost`, `purchase_validation_rejects_bad_input`. Batches are internal; screens show the purchase |
| SKU, product barcode, brand | Changed | Removed (client review 2026-12-23); product names are unique, stock `product_needs_a_price_and_a_unique_name` |
| Main store only receives and distributes | Done | No sales, payments or expenses there; sales `main_store_takes_no_sales_payments_or_expenses` |
| New selling price while purchasing | Done | stock `purchase_can_change_the_selling_price_and_defaults_to_today` |
| Purchase labels with the purchase number as barcode | Done | proforma `batch_labels_render_for_admin_and_own_store_manager` |
| Posted receipts immutable; controlled reversal | Done | stock `reversing_a_purchase_removes_its_stock_unless_already_moved` |
| Transfers in every direction, never negative | Done | db `transfers_move_stock_in_every_direction`, `transfer_cannot_exceed_source_stock` |
| DRAFT → IN_TRANSIT → RECEIVED | Changed | One-step admin transfer (§5b) |
| Adjustments need admin, reason and batch | Done | stock `adjustments_need_admin_reason_and_available_stock` |
| FIFO suggestion with staff confirmation | Changed | Oldest stock is taken automatically, without confirmation; sales `draft_takes_oldest_batches_first_and_checks_stock` |
| Concurrent sales cannot oversell | Done | sales `concurrent_posts_cannot_oversell` |

## Proformas, sales, discounts, payments

| Requirement | Status | Evidence / note |
|---|---|---|
| Proforma with price and availability snapshot, PDF en/rw laid out like the company's delivery-note pad | Done | proforma `marketer_issues_proforma_with_price_and_availability_snapshot`, `proforma_pdf_renders_in_both_languages` |
| Shortage warning but issuance allowed | Done | Snapshot test above; app shortage hint |
| Status derived: pending, partial, converted, expired, cancelled | Done | proforma `past_validity_shows_expired`, `issuer_or_admin_can_cancel_once`; sales `converting_a_proforma_line_blocks_its_cancellation` |
| Sale lines linked to proforma lines | Done | `proforma_item_id`; app "Make a sale from this" |
| Price changed since quote: show difference and confirm | Done (no test) | API returns `quoted_unit_price`; the sale screen shows "Quoted …" and asks to confirm (`sales/[id].tsx`); no automated test |
| Discount | Changed / Done | Percentage per sale (§5b); db `discount_requires_approval_for_current_revision`; sales `discount_needs_admin_approval_for_the_current_draft` |
| Posted sales immutable; admin full reversal | Done | db `posted_sale_deducts_stock_and_becomes_immutable`, `sale_reversal_restores_stock` |
| Reversal needs payments reversed first | Done | db `sale_with_live_payment_cannot_be_reversed` |
| Payments across stores, oldest first, no overpay, same customer | Done | db `payment_settles_debt_across_invoices`, `payment_rejects_overpayment`, `payment_rejects_other_customers_invoice` |
| Payment taken with the invoice, several methods, dated debt | Done | sales `sale_is_paid_by_several_methods_and_the_rest_is_dated`; app sale and payment form tests; e2e flows |
| Debt alerts and reminder emails | Done | sales `due_debts_alert_staff_and_email_each_person_once`; checked hourly from 07:00 Kigali while the API runs (the timer itself has no test) |
| Payment reversal reopens balances | Done | sales `payments_settle_oldest_invoices_and_block_reversal` |
| Idempotency for receipts, transfers, sales, payments | Done | sales `manager_posts_invoice_from_own_store_once`, `payments_settle_oldest_invoices_and_block_reversal`, `retried_purchase_and_transfer_do_not_duplicate` |

## Reports and dashboard

| Requirement | Status | Evidence / note |
|---|---|---|
| Sales, stock, debts, payments, profit (+ expenses) reports with PDF and XLSX | Done | reports `reports_export_to_xlsx_and_pdf`, `profit_subtracts_batch_cost_and_expenses_for_admin_only` |
| Stock movements | Done | `/stock/movements` screen and API |
| Purchases, proformas, marketing performance, full business report (replaces store comparison) | Done | `reports.rs`; `reports_api.rs::purchase_proforma_marketing_and_store_reports_for_admin_only`; e2e business report |
| Every report can be grouped by day | Done | reports `every_report_groups_by_day_with_the_same_totals` |
| Search by document number | Done | sales `search_by_code_finds_only_what_the_role_may_open`; e2e flows |
| Batch profitability | Done | `batch_profit` view; reports profit |
| Reversed transactions excluded from totals | Done | reports `reversed_sales_and_voided_expenses_leave_profit` |
| Role-scoped dashboard with live data | Done | reports `dashboard_is_scoped_by_role` |

## App, language, security

| Requirement | Status | Evidence / note |
|---|---|---|
| Admin, manager, marketer and customer screens | Done | `app/app/(app)/`; phases 7b and 7c in the plan |
| Audit log screen and API | Done | `GET /audit`, `/audit/tables` (admin); `app/app/(app)/audit.tsx`; `reports_api.rs::audit_log_is_listed_for_admin_only`; e2e. Sign-in session rows are hidden unless that table is picked |
| Who is online and what users did (owner request 2026-12-29) | Done | `POST /activity/ping`, `/activity/errors` from the app; `GET /activity/now`, `/usage`, `/log` (admin); `app/app/(app)/activity.tsx`; `activity_api.rs`; e2e. Signed-in users only. Reports from the iOS and Android apps not tried yet |
| Android builds on push to `main`, offered to staff (owner request 2027-01-01) | Done | `android` job in `ci.yml`, `app/eas.json`; `POST /app-builds/expo` (signed by Expo), `GET /app-builds/latest` (admin, manager, marketer); dashboard card; `app_builds_api.rs`, `dashboard.test.tsx`, e2e. Live: the site accepted Expo's report of a build started from GitHub; the dashboard download and a phone install are not confirmed. Setup steps in `docs/deploy.md` |
| Search engines (owner request 2027-01-01) | Done | `app/public/` (`robots.txt`, `sitemap.xml`, link preview tags); title, description and address per public page; Caddy marks other pages `noindex`; e2e |
| Website installable as an app (owner request 2027-01-01) | Done | `app/public/manifest.json` and icons; opens on the dashboard, or sign-in when signed out; e2e. Needs a connection; not tried on a phone |
| Settings (quote validity etc.) | Done | Admin "Business settings" (`GET/PUT /settings`): default proforma validity, company contact details, about text, website prices on/off; `site_api.rs::admin_edits_settings_and_proformas_use_the_default_validity` |
| Product images (`image_url?` in the brief) | Done | One picture per product, stored in object storage, JPEG/PNG/WebP up to 5 MB; `site_api.rs::product_images_are_checked_stored_and_served_publicly` |
| Transfer correction | Done | Admin-only full reversal with reason, refused if the destination no longer holds the stock; `stock_api.rs::reversing_a_transfer_moves_stock_back_unless_it_was_used` |
| Public website (owner request 2026-12-13) | Done, placeholder text | Homepage (`/`), product catalogue with search, category, sort and pages (`/catalogue`), quote request form (`/quote`); quote requests screen for admins and marketers; `site_api.rs` tests and e2e. Company text is placeholder until the owner supplies it (editable in Business settings) |
| English and Kinyarwanda, runtime switch, saved preference | Done | auth `language_preference_is_saved`; `app/src/i18n/` |
| Native-speaker translation review | Owner | `docs/translation-checklist.md` |
| OpenAPI document | Dropped | Owner decision |
| Error monitoring (Sentry) | Partly | API only, off unless `SENTRY_DSN` is set; set on the live server, where Sentry accepts the key, but no real error seen there yet; none in the app |
| Argon2id, short access token, rotating refresh, HttpOnly cookie, CSRF | Done | auth `refresh_rotates_and_reuse_revokes_the_family`, `web_login_uses_httponly_cookie_and_refresh_requires_csrf` |
| Rate-limited sign-in (failed attempts only, per 15 min: 10 per account and IP, 100 per IP; 30 per account from addresses it has never signed in from); single-use hashed tokens | Done | auth `repeated_failed_logins_are_rate_limited`, `failures_from_another_address_cannot_lock_the_owner_out`, `guessing_from_many_addresses_blocks_new_places_but_not_known_ones`, `parallel_failed_logins_cannot_exceed_the_limit`, `successful_logins_do_not_count_toward_the_limit`, `activation_token_is_single_use_and_password_policy_applies` |
| Least-privilege DB roles | Done | `deploy/db/init-roles.sh`; API connects as `elosung_app` |
| Email provider switch (Mailjet API / SMTP) | Done | `config.rs` and `email.rs` unit tests; `docs/email.md` |

## Delivery

| Requirement | Status | Evidence / note |
|---|---|---|
| CI | Done | `.github/workflows/ci.yml`: backend and app checks with coverage, and the e2e suite against a fresh database (not run on GitHub from here; its admin setup step was run locally against an empty database) |
| README, `.env.example`, admin bootstrap without default password | Done | `README.md`; `seed prod` command (`tests/seed_api.rs`) |
| Deployment, backup/restore, SMTP docs | Done | `docs/deploy.md`, `docs/backup-restore.md`, `docs/email.md` |
| Web build, Android debug APK, iOS simulator build | Done | Plan, phase 7d |
| Test coverage | Done | Measured 2026-12-13: backend 86% of lines (`cargo llvm-cov`); app jest 24% of lines (most screens are covered by e2e, which is not measured). Reports uploaded by CI |
| Frontend unit, component and e2e tests | Done | jest: 10 files, 55 tests, including the sale, payment, proforma, purchase and product forms; Playwright `app/e2e/` (24 tests, 35 runs: 8 signed-out, 11 admin at desktop and phone sizes, 5 role-by-role business flows); e2e runs in CI |
| Release signing, store distribution, hosting | Owner | Apple / Google accounts, signing keys, server, domain |
