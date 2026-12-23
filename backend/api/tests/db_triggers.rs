//! Every error a database trigger can raise, one by one: a statement against the business
//! scenario that breaks exactly that rule must fail with that message. Append-only tables are
//! read from `pg_trigger` and each refused operation is tried. A guard test fails when a
//! migration gains a RAISE or a role check with no case here.

mod common;
mod fixture;

use fixture::scenario;
use sqlx::PgPool;

/// `:name` tokens expand to a scenario row id; see `expand`.
const CASES: &[(&str, &str)] = &[
    ("the main store type, code and active state cannot change", "UPDATE stores SET is_active = false WHERE store_type = 'MAIN'"),
    ("the main store type, code and active state cannot change", "UPDATE stores SET store_type = 'MAIN' WHERE store_type = 'BRANCH'"),
    ("an attachment can only be marked deleted, once", "UPDATE attachments SET file_name = 'other.pdf'"),
    // Roles checked inside triggers.
    ("price setter must be", "INSERT INTO product_prices (product_id, price, valid_from, set_by)
        SELECT product_id, 1, now() + interval '1 year', :mgr FROM product_prices LIMIT 1"),
    ("customer login must be", "UPDATE customers SET user_id = :mkt WHERE user_id IS NOT NULL"),
    ("purchase creator must be", "INSERT INTO purchases (supplier_id, purchase_date, store_id, created_by)
        SELECT supplier_id, purchase_date, store_id, :mgr FROM purchases LIMIT 1"),
    ("purchase poster must be", "UPDATE purchases SET posted_by = :mgr"),
    ("transfer creator must be", "UPDATE transfers SET created_by = :mgr"),
    ("transfer reverser must be", "UPDATE transfers SET status = 'REVERSED', reversed_by = :mgr,
        reversed_at = now(), reversal_reason = 'x'"),
    ("proforma issuer must be", "UPDATE proformas SET issued_by =
        (SELECT user_id FROM customers WHERE user_id IS NOT NULL)"),
    ("debt planner must be", "INSERT INTO debt_installments (sale_id, due_date, amount, created_by) VALUES (:posted, '2099-01-01', 1, :mkt)"),
    ("proforma canceller must be", "UPDATE proformas SET cancelled_at = now(), cancelled_by = :mgr"),
    ("seller must be an admin or a manager", "UPDATE sales SET sold_by = :mkt WHERE id = :draft"),
    ("discount requester must be", "INSERT INTO discount_requests (sale_id, sale_revision, percent, reason, requested_by)
        SELECT id, revision, 5, 'x', :mkt FROM sales WHERE id = :draft"),
    ("discount approver must be", "UPDATE discount_requests SET status = 'APPROVED', decided_by = :mgr, decided_at = now()"),
    ("sale reverser must be", "INSERT INTO sale_reversals (sale_id, reason, reversed_by) VALUES (:posted, 'x', :mgr)"),
    ("payment recorder must be", "INSERT INTO payments (number, customer_id, store_id, amount, method, paid_at, recorded_by)
        SELECT 'PAY-T', customer_id, store_id, 1, method, now(), :mkt FROM payments LIMIT 1"),
    ("payment reverser must be", "INSERT INTO payment_reversals (payment_id, reason, reversed_by) VALUES (:payment, 'x', :mgr)"),
    ("expense recorder must be", "INSERT INTO expenses (number, store_id, category_id, amount, expense_date, description, recorded_by)
        SELECT 'EXP-T', store_id, category_id, 1, expense_date, 'x', :mkt FROM expenses LIMIT 1"),
    ("expense voider must be", "UPDATE expenses SET status = 'VOIDED', voided_by = :mgr, voided_at = now(), void_reason = 'x'"),
    // The main store does not trade.
    ("sales cannot be recorded in the main store", "INSERT INTO sales (customer_id, store_id, sold_by)
        SELECT customer_id, (SELECT id FROM stores WHERE store_type = 'MAIN'), :admin FROM sales LIMIT 1"),
    ("payments cannot be recorded in the main store", "INSERT INTO payments (number, customer_id, store_id, amount, method, paid_at, recorded_by)
        SELECT 'PAY-T', customer_id, (SELECT id FROM stores WHERE store_type = 'MAIN'), 1, method, now(), :admin FROM payments LIMIT 1"),
    ("expenses cannot be recorded in the main store", "INSERT INTO expenses (number, store_id, category_id, amount, expense_date, description, recorded_by)
        SELECT 'EXP-T', (SELECT id FROM stores WHERE store_type = 'MAIN'), category_id, 1, expense_date, 'x', :admin FROM expenses LIMIT 1"),
    // Catalogue, people and stock.
    ("needs a selling price", "SET CONSTRAINTS ALL IMMEDIATE;
        INSERT INTO products (category_id, name_en, name_rw, unit) SELECT category_id, 'New', 'New', unit FROM products LIMIT 1"),
    ("needs a selling price", "SET CONSTRAINTS ALL IMMEDIATE;
        UPDATE product_prices SET valid_to = now() + interval '1 day' WHERE valid_to IS NULL"),
    ("a price may only be closed by setting valid_to once", "UPDATE product_prices SET price = price + 1"),
    ("a customer login cannot be relinked", "UPDATE customers SET user_id = NULL WHERE user_id IS NOT NULL"),
    ("user role cannot be changed", "UPDATE users SET role = 'ADMIN' WHERE id = :mkt"),
    ("store_stock is changed only by inserting stock_movements", "UPDATE store_stock SET quantity = quantity"),
    ("stock movement reference", "INSERT INTO stock_movements (store_id, batch_id, movement_type, qty_change, balance_after, ref_type, ref_id, actor_id)
        SELECT :branch, batch_id, 'RECEIPT', 1, 0, 'PURCHASE', ref_id, actor_id
          FROM stock_movements WHERE movement_type = 'RECEIPT' LIMIT 1"),
    ("stock movements do not match the document", "SET CONSTRAINTS ALL IMMEDIATE;
        UPDATE purchases SET status = 'REVERSED'"),
    // Purchases and transfers.
    ("purchases are received into the main store", "UPDATE purchases SET store_id = :branch"),
    ("posted purchases are immutable", "UPDATE purchases SET notes = 'changed'"),
    ("posted purchases cannot be deleted", "DELETE FROM purchases"),
    ("batches can only be added to a draft purchase", "INSERT INTO batches (purchase_id, product_id, qty_received, unit_cost)
        SELECT purchase_id, product_id, 1, 1 FROM batches LIMIT 1"),
    ("a purchase needs at least one batch", "INSERT INTO purchases (supplier_id, purchase_date, store_id, created_by)
        SELECT supplier_id, purchase_date, store_id, created_by FROM purchases LIMIT 1;
        UPDATE purchases SET status = 'POSTED' WHERE status = 'DRAFT'"),
    ("transfers can only be reversed", "UPDATE transfers SET notes = 'changed'"),
    // Proformas.
    ("proformas can only be cancelled, once", "UPDATE proformas SET notes = 'changed'"),
    ("a proforma with converted lines cannot be cancelled", "INSERT INTO sale_items (sale_id, product_id, price_id, proforma_item_id, qty, unit_price, line_total)
        SELECT :draft, product_id, price_id, id, 1, unit_price, unit_price FROM proforma_items;
        UPDATE proformas SET cancelled_at = now(), cancelled_by = issued_by"),
    ("proforma line does not match customer/product or is no longer valid", "UPDATE proformas SET cancelled_at = now(), cancelled_by = issued_by;
        INSERT INTO sale_items (sale_id, product_id, price_id, proforma_item_id, qty, unit_price, line_total)
        SELECT :draft, product_id, price_id, id, 1, unit_price, unit_price FROM proforma_items"),
    ("quantity exceeds what remains on the proforma line", "INSERT INTO sale_items (sale_id, product_id, price_id, proforma_item_id, qty, unit_price, line_total)
        SELECT :draft, product_id, price_id, id, qty + 1, unit_price, round((qty + 1) * unit_price, 2) FROM proforma_items"),
    ("proforma line price does not match the product price", "INSERT INTO proforma_items (proforma_id, product_id, price_id, qty, unit_price, line_total, available_qty_at_issue)
        SELECT proforma_id, product_id, price_id, 1, unit_price + 1, unit_price + 1, 0 FROM proforma_items LIMIT 1"),
    ("cannot add lines to a cancelled proforma", "UPDATE proformas SET cancelled_at = now(), cancelled_by = issued_by;
        INSERT INTO proforma_items (proforma_id, product_id, price_id, qty, unit_price, line_total, available_qty_at_issue)
        SELECT proforma_id, product_id, price_id, 1, unit_price, unit_price, 0 FROM proforma_items LIMIT 1"),
    // Sales.
    ("reversed sales are immutable", "UPDATE sales SET notes = 'changed' WHERE id = :reversed"),
    ("posted sales are immutable", "UPDATE sales SET notes = 'changed' WHERE id = :posted"),
    ("a sale reversal record is required", "UPDATE sales SET status = 'REVERSED' WHERE id = :posted"),
    ("sales are created as drafts", "INSERT INTO sales (customer_id, store_id, sold_by, status)
        SELECT customer_id, store_id, sold_by, 'POSTED' FROM sales LIMIT 1"),
    ("drafts cannot be reversed", "UPDATE sales SET status = 'REVERSED' WHERE id = :draft"),
    ("a sale needs at least one item", "UNALLOCATE_DRAFT; DELETE FROM sale_items WHERE sale_id = :draft;
        UPDATE sales SET status = 'POSTED' WHERE id = :draft"),
    ("sale totals do not match its items", "UPDATE sales SET status = 'POSTED', subtotal = subtotal + 1, total = total + 1 WHERE id = :draft"),
    ("every sale item must be fully allocated to batches", "UNALLOCATE_DRAFT;
        UPDATE sales SET status = 'POSTED' WHERE id = :draft"),
    ("stock must be deducted for every allocated batch", "UPDATE sales SET status = 'POSTED' WHERE id = :draft"),
    ("discount is not approved for this sale revision", "DEDUCT_DRAFT;
        UPDATE sales SET status = 'POSTED', discount_percent = 5 WHERE id = :draft"),
    ("discount amount without an approved percentage", "DEDUCT_DRAFT;
        UPDATE sale_items SET discount_amount = 1, line_total = line_total - 1 WHERE sale_id = :draft;
        UPDATE sales SET status = 'POSTED', discount_amount = 1, total = total - 1 WHERE id = :draft"),
    ("posted sales cannot be deleted", "DELETE FROM sales WHERE id = :posted"),
    ("items of a posted sale are immutable", "UPDATE sale_items SET qty = qty WHERE sale_id = :posted"),
    // Discounts.
    ("discounts are requested against the current draft revision", "INSERT INTO discount_requests (sale_id, sale_revision, percent, reason, requested_by)
        SELECT id, revision + 1, 5, 'x', sold_by FROM sales WHERE id = :draft"),
    ("only pending discount requests can be decided", "UPDATE discount_requests SET status = 'REJECTED', decided_by = :admin, decided_at = now();
        UPDATE discount_requests SET status = 'APPROVED', decided_by = :admin, decided_at = now()"),
    ("the sale changed since the request", "UPDATE discount_requests SET status = 'APPROVED', decided_by = :admin,
        decided_at = now(), sale_revision = sale_revision + 1"),
    ("discount request contents are immutable", "UPDATE discount_requests SET reason = 'changed'"),
    // Reversals and payments.
    ("only posted sales can be reversed", "INSERT INTO sale_reversals (sale_id, reason, reversed_by) VALUES (:draft, 'x', :admin)"),
    ("reverse the payments on this invoice first", "INSERT INTO sale_reversals (sale_id, reason, reversed_by) VALUES (:posted, 'x', :admin)"),
    ("sale reversal recorded but the sale was not reversed", "INSERT INTO payment_reversals (payment_id, reason, reversed_by) VALUES (:payment, 'x', :admin);
        UPDATE payments SET status = 'REVERSED' WHERE id = :payment;
        SET CONSTRAINTS ALL IMMEDIATE;
        INSERT INTO sale_reversals (sale_id, reason, reversed_by) VALUES (:posted, 'x', :admin)"),
    ("payment reversal recorded but the payment was not reversed", "SET CONSTRAINTS ALL IMMEDIATE;
        INSERT INTO payment_reversals (payment_id, reason, reversed_by) VALUES (:payment, 'x', :admin)"),
    ("payments are created posted", "INSERT INTO payments (number, customer_id, store_id, amount, method, paid_at, recorded_by, status)
        SELECT 'PAY-T', customer_id, store_id, 1, method, now(), recorded_by, 'REVERSED' FROM payments LIMIT 1"),
    ("payments can only be reversed", "UPDATE payments SET notes = 'changed' WHERE id = :payment"),
    ("a payment reversal record is required", "UPDATE payments SET status = 'REVERSED' WHERE id = :payment"),
    ("only posted payments can be reversed", "INSERT INTO payment_reversals (payment_id, reason, reversed_by) VALUES (:bounced, 'x', :admin)"),
    ("allocations need a posted payment and a posted invoice", "INSERT INTO payment_allocations (payment_id, sale_id, amount) VALUES (:bounced, :posted, 1)"),
    ("payment and invoice belong to different customers", "INSERT INTO customers (full_name, phone, registered_by) VALUES ('Other', '0788000001', :admin);
        INSERT INTO payments (number, customer_id, store_id, amount, method, paid_at, recorded_by)
        SELECT 'PAY-T', (SELECT id FROM customers WHERE full_name = 'Other'), store_id, 1, method, now(), recorded_by FROM payments LIMIT 1;
        INSERT INTO payment_allocations (payment_id, sale_id, amount)
        SELECT id, :posted, 1 FROM payments WHERE number = 'PAY-T'"),
    ("allocation exceeds the invoice balance", "INSERT INTO payment_allocations (payment_id, sale_id, amount) VALUES (:payment, :posted, 999999)"),
    ("must be fully allocated", "SET CONSTRAINTS ALL IMMEDIATE;
        INSERT INTO payments (number, customer_id, store_id, amount, method, paid_at, recorded_by)
        SELECT 'PAY-T', customer_id, store_id, 1, method, now(), recorded_by FROM payments LIMIT 1"),
    // Debts.
    ("payment dates belong to posted invoices", "INSERT INTO debt_installments (sale_id, due_date, amount, created_by) VALUES (:draft, '2099-01-01', 1, :admin)"),
    ("an unpaid invoice needs a payment date", "SET CONSTRAINTS ALL IMMEDIATE;
        DELETE FROM debt_installments WHERE sale_id = :posted"),
    // Expenses.
    ("expenses are created posted", "INSERT INTO expenses (number, store_id, category_id, amount, expense_date, description, recorded_by, status)
        SELECT 'EXP-T', store_id, category_id, 1, expense_date, 'x', recorded_by, 'VOIDED' FROM expenses LIMIT 1"),
    ("expenses can only be voided", "UPDATE expenses SET description = 'changed'"),
];

fn expand(sql: &str) -> String {
    let unallocate = "DELETE FROM sale_item_batches
        WHERE sale_item_id IN (SELECT id FROM sale_items WHERE sale_id = :draft)";
    let deduct = "INSERT INTO stock_movements (store_id, batch_id, movement_type, qty_change, balance_after, ref_type, ref_id, actor_id)
        SELECT :branch, sb.batch_id, 'SALE', -sb.qty, 0, 'SALE', :draft, :mgr
          FROM sale_item_batches sb JOIN sale_items si ON si.id = sb.sale_item_id WHERE si.sale_id = :draft";
    let mut out = sql
        .replace("UNALLOCATE_DRAFT", unallocate)
        .replace("DEDUCT_DRAFT", deduct);
    for (token, query) in [
        (
            ":admin",
            "(SELECT id FROM users WHERE role = 'ADMIN' ORDER BY created_at LIMIT 1)",
        ),
        (
            ":mgr",
            "(SELECT id FROM users WHERE role = 'STORE_MANAGER')",
        ),
        (":mkt", "(SELECT id FROM users WHERE role = 'MARKETER')"),
        (
            ":branch",
            "(SELECT id FROM stores WHERE store_type = 'BRANCH')",
        ),
        (":draft", "(SELECT id FROM sales WHERE status = 'DRAFT')"),
        (":posted", "(SELECT id FROM sales WHERE status = 'POSTED')"),
        (
            ":reversed",
            "(SELECT id FROM sales WHERE status = 'REVERSED')",
        ),
        (
            ":payment",
            "(SELECT id FROM payments WHERE status = 'POSTED')",
        ),
        (
            ":bounced",
            "(SELECT id FROM payments WHERE status = 'REVERSED')",
        ),
    ] {
        out = out.replace(token, query);
    }
    out
}

async fn expect_error(pool: &PgPool, sql: &str, fragment: &str) -> Option<String> {
    let mut tx = pool.begin().await.unwrap();
    let res = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(&mut *tx)
        .await;
    let _ = tx.rollback().await;
    match res {
        Ok(_) => Some(format!("{fragment}: statement was accepted\n  {sql}")),
        Err(sqlx::Error::Database(e)) if e.message().contains(fragment) => None,
        Err(e) => Some(format!("{fragment}: wrong error {e}\n  {sql}")),
    }
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn every_trigger_error_fires_for_a_breaking_change(pool: PgPool) {
    scenario(pool.clone()).await;
    let mut failures = Vec::new();
    for (fragment, sql) in CASES {
        if let Some(f) = expect_error(&pool, &expand(sql), fragment).await {
            failures.push(f);
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn append_only_tables_refuse_every_blocked_operation(pool: PgPool) {
    scenario(pool.clone()).await;
    let triggers: Vec<(String, i16)> = sqlx::query_as(
        "SELECT t.tgrelid::regclass::text, t.tgtype FROM pg_trigger t
           JOIN pg_proc p ON p.oid = t.tgfoid WHERE p.proname = 'reject_change'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(triggers.len() >= 20, "{triggers:?}");
    let mut failures = Vec::new();
    for (table, kind) in triggers {
        let one = format!("ctid = (SELECT ctid FROM {table} LIMIT 1)");
        let mut ops = Vec::new();
        if kind & 8 != 0 {
            ops.push(("DELETE", format!("DELETE FROM {table} WHERE {one}")));
        }
        if kind & 16 != 0 {
            let col: String = sqlx::query_scalar(
                "SELECT column_name::text FROM information_schema.columns
                  WHERE table_schema = 'public' AND table_name = $1
                    AND is_identity = 'NO' AND is_generated = 'NEVER'
                  ORDER BY ordinal_position LIMIT 1",
            )
            .bind(&table)
            .fetch_one(&pool)
            .await
            .unwrap();
            ops.push((
                "UPDATE",
                format!("UPDATE {table} SET {col} = {col} WHERE {one}"),
            ));
        }
        if kind & 32 != 0 {
            ops.push(("TRUNCATE", format!("TRUNCATE {table} CASCADE")));
        }
        for (op, sql) in ops {
            let fragment = format!("{op} on {table} is not allowed");
            if let Some(f) = expect_error(&pool, &sql, &fragment).await {
                failures.push(f);
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Every RAISE message and every role label passed to `assert_role` / `assert_store_operator`
/// in the migrations must be matched by a case above.
#[test]
fn every_raise_in_the_migrations_has_a_case() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../migrations");
    let mut wanted = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|x| x != "sql") {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("RAISE EXCEPTION '") {
                let msg = rest.split('\'').next().unwrap();
                if msg.starts_with('%') {
                    continue;
                }
                wanted.push(msg.split('%').next().unwrap().trim().to_string());
            }
            for f in ["PERFORM assert_role(", "PERFORM assert_store_operator("] {
                if let Some(rest) = line.strip_prefix(f) {
                    let label = rest.rsplit('\'').nth(1).unwrap();
                    wanted.push(format!("{label} must be"));
                }
            }
        }
    }
    let missing: Vec<_> = wanted
        .iter()
        .filter(|w| {
            !CASES
                .iter()
                .any(|(frag, _)| frag.contains(w.as_str()) || w.contains(frag))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "trigger errors without a case: {missing:?}"
    );
}
