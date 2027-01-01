//! Every CHECK constraint, one by one: a valid row from the business scenario is changed to break
//! exactly that rule, and the database must reject it naming that constraint. Triggers are
//! switched off for these statements (`session_replication_role = replica`) so only the check can
//! fire. A guard test fails when a CHECK constraint has no case here.

mod common;
mod fixture;

use std::collections::BTreeSet;

use fixture::scenario;
use sqlx::PgPool;

/// (constraint, table, SET clause, optional row filter)
const CASES: &[(&str, &str, &str, &str)] = &[
    ("activity_log_kind", "activity_log", "kind = 'OTHER'", ""),
    (
        "activity_log_request_fields",
        "activity_log",
        "method = 'POST'",
        "WHERE kind = 'SCREEN'",
    ),
    ("app_visits_platform", "app_visits", "platform = 'tv'", ""),
    (
        "app_visits_seen_after_start",
        "app_visits",
        "last_seen_at = started_at - interval '1 second'",
        "",
    ),
    (
        "attachments_content_type",
        "attachments",
        "content_type = 'text/html'",
        "",
    ),
    (
        "attachments_deleted_pair",
        "attachments",
        "deleted_at = now()",
        "",
    ),
    (
        "attachments_file_name",
        "attachments",
        "file_name = 'a/b.pdf'",
        "",
    ),
    (
        "attachments_object_key_format",
        "attachments",
        "object_key = 'attachments/../x'",
        "",
    ),
    (
        "attachments_one_owner",
        "attachments",
        "sale_id = purchase_id",
        "",
    ),
    ("attachments_sha256", "attachments", "sha256 = 'x'", ""),
    (
        "attachments_size",
        "attachments",
        "size_bytes = 10485761",
        "",
    ),
    (
        "document_archives_language",
        "document_archives",
        "language = 'fr'",
        "WHERE sale_id IS NOT NULL",
    ),
    (
        "document_archives_language_for_invoices",
        "document_archives",
        "language = NULL",
        "WHERE sale_id IS NOT NULL",
    ),
    (
        "document_archives_object_key_format",
        "document_archives",
        "object_key = 'archive/x.pdf'",
        "",
    ),
    (
        "document_archives_one_document",
        "document_archives",
        "proforma_id = sale_id",
        "WHERE sale_id IS NOT NULL",
    ),
    (
        "document_archives_sha256",
        "document_archives",
        "sha256 = 'x'",
        "",
    ),
    (
        "document_archives_size",
        "document_archives",
        "size_bytes = 0",
        "",
    ),
    (
        "audit_log_action_check",
        "audit_log",
        "action = 'MERGE'",
        "",
    ),
    (
        "auth_sessions_access_pair",
        "auth_sessions",
        "access_token_hash = 'x', access_expires_at = NULL",
        "",
    ),
    (
        "auth_sessions_expiry_after_creation",
        "auth_sessions",
        "expires_at = created_at",
        "",
    ),
    (
        "auth_tokens_expiry_after_creation",
        "auth_tokens",
        "expires_at = created_at",
        "",
    ),
    (
        "batches_extra_unit_cost_check",
        "batches",
        "extra_unit_cost = -1",
        "",
    ),
    (
        "batches_qty_received_check",
        "batches",
        "qty_received = -1",
        "",
    ),
    ("batches_unit_cost_check", "batches", "unit_cost = -1", ""),
    (
        "categories_name_en_check",
        "categories",
        "name_en = '  '",
        "",
    ),
    (
        "categories_name_rw_check",
        "categories",
        "name_rw = '  '",
        "",
    ),
    (
        "customers_email_check",
        "customers",
        "email = 'not-an-email'",
        "",
    ),
    (
        "customers_full_name_check",
        "customers",
        "full_name = ' '",
        "",
    ),
    ("customers_phone_check", "customers", "phone = ' '", ""),
    (
        "debt_installments_amount_check",
        "debt_installments",
        "amount = 0",
        "",
    ),
    (
        "discount_requests_decision_fields",
        "discount_requests",
        "status = 'APPROVED', decided_by = NULL, decided_at = NULL",
        "",
    ),
    (
        "discount_requests_percent_check",
        "discount_requests",
        "percent = 101",
        "",
    ),
    (
        "discount_requests_reason_check",
        "discount_requests",
        "reason = ' '",
        "",
    ),
    (
        "document_sequences_last_value_check",
        "document_sequences",
        "last_value = -1",
        "",
    ),
    (
        "document_sequences_prefix_check",
        "document_sequences",
        "prefix = 'XYZ'",
        "",
    ),
    (
        "document_sequences_year_check",
        "document_sequences",
        "year = 1999",
        "",
    ),
    (
        "expense_categories_name_en_check",
        "expense_categories",
        "name_en = ' '",
        "",
    ),
    (
        "expense_categories_name_rw_check",
        "expense_categories",
        "name_rw = ' '",
        "",
    ),
    ("expenses_amount_check", "expenses", "amount = 0", ""),
    (
        "expenses_description_check",
        "expenses",
        "description = ' '",
        "",
    ),
    (
        "expenses_void_fields",
        "expenses",
        "status = 'VOIDED', voided_by = NULL",
        "",
    ),
    (
        "idempotency_keys_key_check",
        "idempotency_keys",
        "key = 'short'",
        "",
    ),
    (
        "payment_allocations_amount_check",
        "payment_allocations",
        "amount = 0",
        "",
    ),
    (
        "payment_reversals_reason_check",
        "payment_reversals",
        "reason = ' '",
        "",
    ),
    ("payments_amount_check", "payments", "amount = 0", ""),
    (
        "product_images_object_key_format",
        "product_images",
        "object_key = 'products/x'",
        "",
    ),
    (
        "product_images_size",
        "product_images",
        "size_bytes = 0",
        "",
    ),
    (
        "product_images_content_type_check",
        "product_images",
        "content_type = 'image/gif'",
        "",
    ),
    (
        "product_prices_price_check",
        "product_prices",
        "price = 0",
        "",
    ),
    (
        "product_prices_valid_range",
        "product_prices",
        "valid_to = valid_from",
        "",
    ),
    ("products_min_stock_check", "products", "min_stock = -1", ""),
    ("products_name_en_check", "products", "name_en = ' '", ""),
    ("products_name_rw_check", "products", "name_rw = ' '", ""),
    ("products_unit_check", "products", "unit = ' '", ""),
    (
        "proforma_items_available_qty_at_issue_check",
        "proforma_items",
        "available_qty_at_issue = -1",
        "",
    ),
    ("proforma_items_qty_check", "proforma_items", "qty = 0", ""),
    (
        "proforma_items_total",
        "proforma_items",
        "line_total = line_total + 1",
        "",
    ),
    (
        "proforma_items_unit_price_check",
        "proforma_items",
        "unit_price = 0, line_total = 0",
        "",
    ),
    (
        "proformas_cancel_fields",
        "proformas",
        "cancelled_at = now(), cancelled_by = NULL",
        "",
    ),
    (
        "proformas_validity",
        "proformas",
        "valid_until = issued_at",
        "",
    ),
    (
        "purchases_posted_fields",
        "purchases",
        "status = 'DRAFT'",
        "WHERE status = 'POSTED'",
    ),
    (
        "quote_requests_company_check",
        "quote_requests",
        "company = repeat('x', 201)",
        "",
    ),
    (
        "quote_requests_email_check",
        "quote_requests",
        "email = repeat('x', 255)",
        "",
    ),
    (
        "quote_requests_handled",
        "quote_requests",
        "status = 'HANDLED'",
        "WHERE status = 'NEW'",
    ),
    (
        "quote_requests_items_check",
        "quote_requests",
        "items = '{}'::jsonb",
        "",
    ),
    (
        "quote_requests_message_check",
        "quote_requests",
        "message = repeat('x', 2001)",
        "",
    ),
    (
        "quote_requests_name_check",
        "quote_requests",
        "name = ' '",
        "",
    ),
    (
        "quote_requests_phone_check",
        "quote_requests",
        "phone = '12'",
        "",
    ),
    (
        "sale_item_batches_net_revenue_check",
        "sale_item_batches",
        "net_revenue = -1",
        "",
    ),
    (
        "sale_item_batches_qty_check",
        "sale_item_batches",
        "qty = 0",
        "",
    ),
    (
        "sale_item_batches_unit_cost_snapshot_check",
        "sale_item_batches",
        "unit_cost_snapshot = -1",
        "",
    ),
    (
        "sale_items_discount_amount_check",
        "sale_items",
        "discount_amount = -1",
        "",
    ),
    (
        "sale_items_discount_le_gross",
        "sale_items",
        "discount_amount = round(qty * unit_price, 2) + 1, line_total = -1",
        "",
    ),
    ("sale_items_qty_check", "sale_items", "qty = 0", ""),
    (
        "sale_items_total",
        "sale_items",
        "line_total = line_total + 1",
        "",
    ),
    (
        "sale_items_unit_price_check",
        "sale_items",
        "unit_price = 0, discount_amount = 0, line_total = 0",
        "",
    ),
    (
        "sale_reversals_reason_check",
        "sale_reversals",
        "reason = ' '",
        "",
    ),
    (
        "sales_discount_amount_check",
        "sales",
        "discount_amount = -1",
        "",
    ),
    (
        "sales_discount_percent_check",
        "sales",
        "discount_percent = 101",
        "",
    ),
    (
        "sales_posted_fields",
        "sales",
        "status = 'DRAFT'",
        "WHERE status = 'POSTED'",
    ),
    ("sales_revision_check", "sales", "revision = 0", ""),
    ("sales_subtotal_check", "sales", "subtotal = -1", ""),
    ("sales_total_check", "sales", "total = -1", ""),
    ("sales_totals", "sales", "total = total + 1", ""),
    ("settings_key_check", "settings", "key = 'Not Valid'", ""),
    (
        "stock_movements_adjustment_reason",
        "stock_movements",
        "reason = NULL",
        "WHERE movement_type = 'ADJUSTMENT'",
    ),
    (
        "stock_movements_balance_after_check",
        "stock_movements",
        "balance_after = -1",
        "",
    ),
    (
        "stock_movements_qty_change_check",
        "stock_movements",
        "qty_change = 0",
        "",
    ),
    (
        "stock_movements_ref_matches_type",
        "stock_movements",
        "ref_type = 'SALE'",
        "WHERE movement_type = 'RECEIPT'",
    ),
    (
        "stock_movements_sign",
        "stock_movements",
        "qty_change = -1",
        "WHERE movement_type = 'RECEIPT'",
    ),
    (
        "store_stock_quantity_check",
        "store_stock",
        "quantity = -1",
        "",
    ),
    ("stores_code_check", "stores", "code = 'bad code'", ""),
    ("stores_name_check", "stores", "name = ' '", ""),
    (
        "suppliers_company_name_check",
        "suppliers",
        "company_name = ' '",
        "",
    ),
    ("transfer_items_qty_check", "transfer_items", "qty = 0", ""),
    (
        "transfers_distinct_stores",
        "transfers",
        "to_store_id = from_store_id",
        "",
    ),
    (
        "transfers_reversal_fields",
        "transfers",
        "status = 'REVERSED'",
        "WHERE status = 'POSTED'",
    ),
    (
        "users_customer_login_requires_verified_email",
        "users",
        "email_verified_at = NULL",
        "WHERE role = 'CUSTOMER'",
    ),
    ("users_email_check", "users", "email = 'not-an-email'", ""),
    ("users_full_name_check", "users", "full_name = ' '", ""),
    (
        "users_has_login_identifier",
        "users",
        "email = NULL, username = NULL",
        "WHERE role = 'ADMIN'",
    ),
    (
        "users_login_requires_password",
        "users",
        "password_hash = NULL",
        "WHERE role = 'ADMIN'",
    ),
    (
        "users_manager_has_store",
        "users",
        "store_id = NULL",
        "WHERE role = 'STORE_MANAGER'",
    ),
    ("users_username_check", "users", "username = 'A'", ""),
];

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn every_check_constraint_has_a_case(pool: PgPool) {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT conname::text FROM pg_constraint
          WHERE contype = 'c' AND connamespace = 'public'::regnamespace",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let in_db: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let covered: BTreeSet<&str> = CASES.iter().map(|c| c.0).collect();
    let missing: Vec<_> = in_db.difference(&covered).collect();
    let stale: Vec<_> = covered.difference(&in_db).collect();
    assert!(
        missing.is_empty(),
        "CHECK constraints without a case: {missing:?}"
    );
    assert!(
        stale.is_empty(),
        "cases for constraints that no longer exist: {stale:?}"
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn every_check_constraint_rejects_a_breaking_change(pool: PgPool) {
    scenario(pool.clone()).await;
    let mut failures = Vec::new();
    for (name, table, set, filter) in CASES {
        let sql = format!(
            "UPDATE {table} SET {set} WHERE ctid = (SELECT ctid FROM {table} {filter} LIMIT 1)"
        );
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL session_replication_role = replica")
            .execute(&mut *tx)
            .await
            .unwrap();
        match sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
            .execute(&mut *tx)
            .await
        {
            Ok(done) if done.rows_affected() == 0 => {
                failures.push(format!("{name}: no {table} row to change"))
            }
            Ok(_) => failures.push(format!("{name}: change was accepted ({sql})")),
            Err(sqlx::Error::Database(e)) if e.constraint() == Some(name) => {}
            Err(e) => failures.push(format!("{name}: wrong error {e}")),
        }
        tx.rollback().await.unwrap();
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
