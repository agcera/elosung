//! Integration tests for rules enforced by the database itself (backend/migrations).
//! Each test gets a fresh database from `sqlx::test`; DATABASE_URL must point at a server
//! where the user can create databases.

use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

struct Fx {
    admin: Uuid,
    manager_branch: Uuid,
    marketer: Uuid,
    main: Uuid,
    branch: Uuid,
    branch2: Uuid,
    product: Uuid,
    price: Uuid,
    supplier: Uuid,
    customer: Uuid,
    customer2: Uuid,
}

async fn id(conn: &mut PgConnection, sql: &'static str) -> Uuid {
    sqlx::query_scalar(sql).fetch_one(conn).await.unwrap()
}

async fn setup(pool: &PgPool) -> Fx {
    let c = &mut *pool.acquire().await.unwrap();
    let main = id(c, "INSERT INTO stores (code,name,location,store_type) VALUES ('MAIN','Main','Kigali','MAIN') RETURNING id").await;
    let branch = id(c, "INSERT INTO stores (code,name,location,store_type) VALUES ('BR1','Branch 1','Musanze','BRANCH') RETURNING id").await;
    let branch2 = id(c, "INSERT INTO stores (code,name,location,store_type) VALUES ('BR2','Branch 2','Huye','BRANCH') RETURNING id").await;
    let admin = id(
        c,
        "INSERT INTO users (role,full_name,phone) VALUES ('ADMIN','Admin','1') RETURNING id",
    )
    .await;
    let manager_branch: Uuid = sqlx::query_scalar(
        "INSERT INTO users (role,store_id,full_name,phone) VALUES ('STORE_MANAGER',$1,'Mgr','2') RETURNING id",
    )
    .bind(branch)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    let marketer = id(
        c,
        "INSERT INTO users (role,full_name,phone) VALUES ('MARKETER','Mkt','3') RETURNING id",
    )
    .await;
    let category = id(c, "INSERT INTO categories (name_en,name_rw) VALUES ('Electrical','Amashanyarazi') RETURNING id").await;
    let (product, price): (Uuid, Uuid) = sqlx::query_as(
        "WITH p AS (INSERT INTO products (category_id,name_en,name_rw,unit) VALUES ($1,'Socket','Soketi','pc') RETURNING id)
         INSERT INTO product_prices (product_id,price,valid_from,set_by)
         SELECT id,3000,now() - interval '1 day',$2 FROM p RETURNING product_id, id",
    )
    .bind(category)
    .bind(admin)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    let supplier = id(c, "INSERT INTO suppliers (company_name,contact_person,phone) VALUES ('Sup','Sam','4') RETURNING id").await;
    let customer: Uuid = sqlx::query_scalar(
        "INSERT INTO customers (full_name,phone,registered_by) VALUES ('Cust A','5',$1) RETURNING id",
    )
    .bind(admin)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    let customer2: Uuid = sqlx::query_scalar(
        "INSERT INTO customers (full_name,phone,registered_by) VALUES ('Cust B','6',$1) RETURNING id",
    )
    .bind(admin)
    .fetch_one(&mut *c)
    .await
    .unwrap();
    Fx {
        admin,
        manager_branch,
        marketer,
        main,
        branch,
        branch2,
        product,
        price,
        supplier,
        customer,
        customer2,
    }
}

fn d(v: i64) -> Decimal {
    Decimal::from(v)
}

fn err_text(e: sqlx::Error) -> String {
    match e.as_database_error() {
        Some(db) => db.message().to_string(),
        None => e.to_string(),
    }
}

/// Posts a purchase of one batch into the main store and returns the batch id.
async fn receive(pool: &PgPool, fx: &Fx, qty: i64, cost: i64) -> Uuid {
    let mut tx = pool.begin().await.unwrap();
    let purchase: Uuid = sqlx::query_scalar(
        "INSERT INTO purchases (supplier_id,purchase_date,store_id,created_by)
         VALUES ($1,current_date,$2,$3) RETURNING id",
    )
    .bind(fx.supplier)
    .bind(fx.main)
    .bind(fx.admin)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let batch: Uuid = sqlx::query_scalar(
        "INSERT INTO batches (purchase_id,product_id,qty_received,unit_cost) VALUES ($1,$2,$3,$4) RETURNING id",
    )
    .bind(purchase).bind(fx.product).bind(d(qty)).bind(d(cost))
    .fetch_one(&mut *tx).await.unwrap();
    movement(
        &mut tx, fx.main, batch, "RECEIPT", qty, "PURCHASE", purchase, fx.admin,
    )
    .await
    .unwrap();
    sqlx::query("UPDATE purchases SET status='POSTED', posted_by=$2, posted_at=now(), number=next_document_number('PUR') WHERE id=$1")
        .bind(purchase).bind(fx.admin).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    batch
}

/// Receives a batch and moves all of it to the first branch, where it can be sold.
async fn receive_at_branch(pool: &PgPool, fx: &Fx, qty: i64, cost: i64) -> Uuid {
    let batch = receive(pool, fx, qty, cost).await;
    transfer(pool, fx, fx.main, fx.branch, batch, qty)
        .await
        .unwrap();
    batch
}

#[allow(clippy::too_many_arguments)]
async fn movement(
    tx: &mut Transaction<'_, Postgres>,
    store: Uuid,
    batch: Uuid,
    kind: &str,
    qty: i64,
    ref_type: &str,
    ref_id: Uuid,
    actor: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO stock_movements (store_id,batch_id,movement_type,qty_change,balance_after,ref_type,ref_id,actor_id,reason)
         VALUES ($1,$2,$3::movement_type,$4,0,$5::movement_ref,$6,$7,'test')",
    )
    .bind(store).bind(batch).bind(kind).bind(d(qty)).bind(ref_type).bind(ref_id).bind(actor)
    .execute(&mut **tx).await.map(|_| ())
}

async fn stock(pool: &PgPool, store: Uuid, batch: Uuid) -> Decimal {
    sqlx::query_scalar(
        "SELECT coalesce((SELECT quantity FROM store_stock WHERE store_id=$1 AND batch_id=$2),0)",
    )
    .bind(store)
    .bind(batch)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Moves `qty` of a batch between stores as one admin transfer.
async fn transfer(
    pool: &PgPool,
    fx: &Fx,
    from: Uuid,
    to: Uuid,
    batch: Uuid,
    qty: i64,
) -> Result<Uuid, String> {
    let mut tx = pool.begin().await.unwrap();
    let t: Uuid = sqlx::query_scalar(
        "INSERT INTO transfers (number,from_store_id,to_store_id,created_by) VALUES (next_document_number('TRF'),$1,$2,$3) RETURNING id",
    )
    .bind(from).bind(to).bind(fx.admin).fetch_one(&mut *tx).await.map_err(err_text)?;
    sqlx::query("INSERT INTO transfer_items (transfer_id,batch_id,qty) VALUES ($1,$2,$3)")
        .bind(t)
        .bind(batch)
        .bind(d(qty))
        .execute(&mut *tx)
        .await
        .map_err(err_text)?;
    movement(
        &mut tx,
        from,
        batch,
        "TRANSFER_OUT",
        -qty,
        "TRANSFER",
        t,
        fx.admin,
    )
    .await
    .map_err(err_text)?;
    movement(
        &mut tx,
        to,
        batch,
        "TRANSFER_IN",
        qty,
        "TRANSFER",
        t,
        fx.admin,
    )
    .await
    .map_err(err_text)?;
    tx.commit().await.map_err(err_text)?;
    Ok(t)
}

/// Creates a draft sale at `store` with one line allocated to `batch`; returns (sale, item).
async fn draft_sale(
    pool: &PgPool,
    fx: &Fx,
    store: Uuid,
    seller: Uuid,
    customer: Uuid,
    batch: Uuid,
    qty: i64,
) -> (Uuid, Uuid) {
    let sale: Uuid = sqlx::query_scalar(
        "INSERT INTO sales (customer_id,store_id,sold_by) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(customer)
    .bind(store)
    .bind(seller)
    .fetch_one(pool)
    .await
    .unwrap();
    let item: Uuid = sqlx::query_scalar(
        "INSERT INTO sale_items (sale_id,product_id,price_id,qty,unit_price,line_total) VALUES ($1,$2,$3,$4,3000,$5) RETURNING id",
    )
    .bind(sale).bind(fx.product).bind(fx.price).bind(d(qty)).bind(d(qty * 3000))
    .fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO sale_item_batches (sale_item_id,batch_id,qty,unit_cost_snapshot,net_revenue) VALUES ($1,$2,$3,2000,$4)")
        .bind(item).bind(batch).bind(d(qty)).bind(d(qty * 3000)).execute(pool).await.unwrap();
    sqlx::query("UPDATE sales SET subtotal=$2, total=$2 WHERE id=$1")
        .bind(sale)
        .bind(d(qty * 3000))
        .execute(pool)
        .await
        .unwrap();
    (sale, item)
}

async fn post_sale(
    pool: &PgPool,
    store: Uuid,
    sale: Uuid,
    batch: Uuid,
    qty: i64,
    actor: Uuid,
) -> Result<(), String> {
    let mut tx = pool.begin().await.unwrap();
    movement(&mut tx, store, batch, "SALE", -qty, "SALE", sale, actor)
        .await
        .map_err(err_text)?;
    sqlx::query("UPDATE sales SET status='POSTED', number=next_document_number('INV'), posted_at=now() WHERE id=$1")
        .bind(sale).execute(&mut *tx).await.map_err(err_text)?;
    sqlx::query(
        "INSERT INTO debt_installments (sale_id, due_date, amount, created_by)
         SELECT id, '2099-01-01', total, $2 FROM sales WHERE id = $1",
    )
    .bind(sale)
    .bind(actor)
    .execute(&mut *tx)
    .await
    .map_err(err_text)?;
    tx.commit().await.map_err(err_text)
}

async fn record_payment(
    pool: &PgPool,
    fx: &Fx,
    customer: Uuid,
    amount: i64,
    allocs: &[(Uuid, i64)],
) -> Result<Uuid, String> {
    let mut tx = pool.begin().await.unwrap();
    let p: Uuid = sqlx::query_scalar(
        "INSERT INTO payments (number,customer_id,store_id,amount,method,paid_at,recorded_by)
         VALUES (next_document_number('PAY'),$1,$2,$3,'CASH',now(),$4) RETURNING id",
    )
    .bind(customer)
    .bind(fx.branch)
    .bind(d(amount))
    .bind(fx.admin)
    .fetch_one(&mut *tx)
    .await
    .map_err(err_text)?;
    for (sale, amt) in allocs {
        sqlx::query(
            "INSERT INTO payment_allocations (payment_id,sale_id,amount) VALUES ($1,$2,$3)",
        )
        .bind(p)
        .bind(sale)
        .bind(d(*amt))
        .execute(&mut *tx)
        .await
        .map_err(err_text)?;
    }
    tx.commit().await.map_err(err_text)?;
    Ok(p)
}

// Stock & ledger -------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn receipt_credits_main_store_and_sets_balance(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive(&pool, &fx, 100, 2000).await;
    assert_eq!(stock(&pool, fx.main, batch).await, d(100));
    let balance: Decimal =
        sqlx::query_scalar("SELECT balance_after FROM stock_movements WHERE batch_id=$1")
            .bind(batch)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(balance, d(100));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn store_stock_cannot_be_edited_directly(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive(&pool, &fx, 10, 2000).await;
    let e = sqlx::query("UPDATE store_stock SET quantity = 999 WHERE batch_id=$1")
        .bind(batch)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(err_text(e).contains("only by inserting stock_movements"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn ledger_is_append_only(pool: PgPool) {
    let fx = setup(&pool).await;
    receive(&pool, &fx, 10, 2000).await;
    let e = sqlx::query("DELETE FROM stock_movements")
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(err_text(e).contains("not allowed"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn draft_purchase_cannot_hold_stock_at_commit(pool: PgPool) {
    let fx = setup(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    let purchase: Uuid = sqlx::query_scalar(
        "INSERT INTO purchases (supplier_id,purchase_date,store_id,created_by) VALUES ($1,current_date,$2,$3) RETURNING id",
    )
    .bind(fx.supplier).bind(fx.main).bind(fx.admin).fetch_one(&mut *tx).await.unwrap();
    let batch: Uuid = sqlx::query_scalar(
        "INSERT INTO batches (purchase_id,product_id,qty_received,unit_cost) VALUES ($1,$2,10,100) RETURNING id",
    )
    .bind(purchase).bind(fx.product).fetch_one(&mut *tx).await.unwrap();
    movement(
        &mut tx, fx.main, batch, "RECEIPT", 10, "PURCHASE", purchase, fx.admin,
    )
    .await
    .unwrap();
    let e = tx.commit().await.unwrap_err();
    assert!(err_text(e).contains("do not match the document"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn purchases_must_go_to_main_store(pool: PgPool) {
    let fx = setup(&pool).await;
    let e = sqlx::query(
        "INSERT INTO purchases (supplier_id,purchase_date,store_id,created_by) VALUES ($1,current_date,$2,$3)",
    )
    .bind(fx.supplier).bind(fx.branch).bind(fx.admin).execute(&pool).await.unwrap_err();
    assert!(err_text(e).contains("main store"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn landed_cost_includes_extra_cost(pool: PgPool) {
    let fx = setup(&pool).await;
    let purchase: Uuid = sqlx::query_scalar(
        "INSERT INTO purchases (supplier_id,purchase_date,store_id,created_by) VALUES ($1,current_date,$2,$3) RETURNING id",
    )
    .bind(fx.supplier).bind(fx.main).bind(fx.admin).fetch_one(&pool).await.unwrap();
    let landed: Decimal = sqlx::query_scalar(
        "INSERT INTO batches (purchase_id,product_id,qty_received,unit_cost,extra_unit_cost) VALUES ($1,$2,100,2000,50) RETURNING landed_unit_cost",
    )
    .bind(purchase).bind(fx.product).fetch_one(&pool).await.unwrap();
    assert_eq!(landed, d(2050));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn a_product_has_one_batch_per_purchase(pool: PgPool) {
    let fx = setup(&pool).await;
    let purchase: Uuid = sqlx::query_scalar(
        "INSERT INTO purchases (supplier_id,purchase_date,store_id,created_by) VALUES ($1,current_date,$2,$3) RETURNING id",
    )
    .bind(fx.supplier).bind(fx.main).bind(fx.admin).fetch_one(&pool).await.unwrap();
    let add = |cost: i64| {
        sqlx::query("INSERT INTO batches (purchase_id,product_id,qty_received,unit_cost) VALUES ($1,$2,10,$3)")
            .bind(purchase)
            .bind(fx.product)
            .bind(d(cost))
            .execute(&pool)
    };
    add(100).await.unwrap();
    let e = add(200).await.unwrap_err();
    assert_eq!(
        e.as_database_error().and_then(|e| e.constraint()),
        Some("batches_purchase_product_key")
    );
}

// Transfers ------------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn transfers_move_stock_in_every_direction(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive(&pool, &fx, 100, 2000).await;
    transfer(&pool, &fx, fx.main, fx.branch, batch, 60)
        .await
        .unwrap();
    transfer(&pool, &fx, fx.branch, fx.branch2, batch, 20)
        .await
        .unwrap();
    transfer(&pool, &fx, fx.branch2, fx.main, batch, 5)
        .await
        .unwrap();
    assert_eq!(stock(&pool, fx.main, batch).await, d(45));
    assert_eq!(stock(&pool, fx.branch, batch).await, d(40));
    assert_eq!(stock(&pool, fx.branch2, batch).await, d(15));
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_reconciliation")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn transfer_cannot_exceed_source_stock(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive(&pool, &fx, 10, 2000).await;
    let e = transfer(&pool, &fx, fx.main, fx.branch, batch, 11)
        .await
        .unwrap_err();
    assert!(
        e.contains("store_stock_quantity_check") || e.contains("violates check constraint"),
        "{e}"
    );
    assert_eq!(stock(&pool, fx.main, batch).await, d(10));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn only_admin_creates_transfers(pool: PgPool) {
    let fx = setup(&pool).await;
    let e = sqlx::query(
        "INSERT INTO transfers (number,from_store_id,to_store_id,created_by) VALUES ('T',$1,$2,$3)",
    )
    .bind(fx.main)
    .bind(fx.branch)
    .bind(fx.manager_branch)
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(err_text(e).contains("transfer creator"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn transfer_with_one_sided_ledger_fails_at_commit(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive(&pool, &fx, 10, 2000).await;
    let mut tx = pool.begin().await.unwrap();
    let t: Uuid = sqlx::query_scalar(
        "INSERT INTO transfers (number,from_store_id,to_store_id,created_by) VALUES ('T-1',$1,$2,$3) RETURNING id",
    )
    .bind(fx.main).bind(fx.branch).bind(fx.admin).fetch_one(&mut *tx).await.unwrap();
    sqlx::query("INSERT INTO transfer_items (transfer_id,batch_id,qty) VALUES ($1,$2,5)")
        .bind(t)
        .bind(batch)
        .execute(&mut *tx)
        .await
        .unwrap();
    movement(
        &mut tx,
        fx.main,
        batch,
        "TRANSFER_OUT",
        -5,
        "TRANSFER",
        t,
        fx.admin,
    )
    .await
    .unwrap();
    let e = tx.commit().await.unwrap_err();
    assert!(err_text(e).contains("do not match the document"));
}

// Sales ----------------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn posted_sale_deducts_stock_and_becomes_immutable(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive(&pool, &fx, 100, 2000).await;
    transfer(&pool, &fx, fx.main, fx.branch, batch, 100)
        .await
        .unwrap();
    let (sale, _) = draft_sale(
        &pool,
        &fx,
        fx.branch,
        fx.manager_branch,
        fx.customer,
        batch,
        60,
    )
    .await;
    post_sale(&pool, fx.branch, sale, batch, 60, fx.manager_branch)
        .await
        .unwrap();
    assert_eq!(stock(&pool, fx.branch, batch).await, d(40));
    let e = sqlx::query("UPDATE sales SET notes='x' WHERE id=$1")
        .bind(sale)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(err_text(e).contains("posted sales are immutable"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn sale_cannot_oversell(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive_at_branch(&pool, &fx, 5, 2000).await;
    let (sale, _) = draft_sale(&pool, &fx, fx.branch, fx.admin, fx.customer, batch, 6).await;
    let e = post_sale(&pool, fx.branch, sale, batch, 6, fx.admin)
        .await
        .unwrap_err();
    assert!(e.contains("check constraint"), "{e}");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn posting_without_ledger_rows_fails(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive_at_branch(&pool, &fx, 5, 2000).await;
    let (sale, _) = draft_sale(&pool, &fx, fx.branch, fx.admin, fx.customer, batch, 2).await;
    let e = sqlx::query(
        "UPDATE sales SET status='POSTED', number='INV-X', posted_at=now() WHERE id=$1",
    )
    .bind(sale)
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(err_text(e).contains("stock must be deducted"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn manager_cannot_sell_in_another_store(pool: PgPool) {
    let fx = setup(&pool).await;
    let e = sqlx::query("INSERT INTO sales (customer_id,store_id,sold_by) VALUES ($1,$2,$3)")
        .bind(fx.customer)
        .bind(fx.branch2)
        .bind(fx.manager_branch)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(err_text(e).contains("manager of the store"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn discount_requires_approval_for_current_revision(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive(&pool, &fx, 100, 2000).await;
    transfer(&pool, &fx, fx.main, fx.branch, batch, 100)
        .await
        .unwrap();
    let (sale, item) = draft_sale(
        &pool,
        &fx,
        fx.branch,
        fx.manager_branch,
        fx.customer,
        batch,
        10,
    )
    .await;
    let rev: i32 = sqlx::query_scalar("SELECT revision FROM sales WHERE id=$1")
        .bind(sale)
        .fetch_one(&pool)
        .await
        .unwrap();
    let req: Uuid = sqlx::query_scalar(
        "INSERT INTO discount_requests (sale_id,sale_revision,percent,reason,requested_by) VALUES ($1,$2,10,'loyal',$3) RETURNING id",
    )
    .bind(sale).bind(rev).bind(fx.manager_branch).fetch_one(&pool).await.unwrap();

    let e = sqlx::query("UPDATE discount_requests SET status='APPROVED', decided_by=$2, decided_at=now() WHERE id=$1")
        .bind(req).bind(fx.manager_branch).execute(&pool).await.unwrap_err();
    assert!(err_text(e).contains("discount approver"));

    sqlx::query("UPDATE discount_requests SET status='APPROVED', decided_by=$2, decided_at=now() WHERE id=$1")
        .bind(req).bind(fx.admin).execute(&pool).await.unwrap();

    // Changing the draft invalidates the approval.
    sqlx::query("UPDATE sale_items SET qty=9, line_total=27000 WHERE id=$1")
        .bind(item)
        .execute(&pool)
        .await
        .unwrap();
    let status: String =
        sqlx::query_scalar("SELECT status::text FROM discount_requests WHERE id=$1")
            .bind(req)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "INVALIDATED");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn approved_discount_survives_line_allocation_and_posts(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive_at_branch(&pool, &fx, 100, 2000).await;
    let (sale, item) = draft_sale(&pool, &fx, fx.branch, fx.admin, fx.customer, batch, 10).await;
    let rev: i32 = sqlx::query_scalar("SELECT revision FROM sales WHERE id=$1")
        .bind(sale)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO discount_requests (sale_id,sale_revision,percent,reason,requested_by,status,decided_by,decided_at)
         VALUES ($1,$2,10,'admin grant',$3,'APPROVED',$3,now())",
    )
    .bind(sale).bind(rev).bind(fx.admin).execute(&pool).await.unwrap();
    sqlx::query("UPDATE sale_items SET discount_amount=3000, line_total=27000 WHERE id=$1")
        .bind(item)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE sales SET discount_percent=10, discount_amount=3000, total=27000 WHERE id=$1",
    )
    .bind(sale)
    .execute(&pool)
    .await
    .unwrap();
    post_sale(&pool, fx.branch, sale, batch, 10, fx.admin)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn unapproved_discount_blocks_posting(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive_at_branch(&pool, &fx, 100, 2000).await;
    let (sale, item) = draft_sale(&pool, &fx, fx.branch, fx.admin, fx.customer, batch, 10).await;
    sqlx::query("UPDATE sale_items SET discount_amount=3000, line_total=27000 WHERE id=$1")
        .bind(item)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE sales SET discount_percent=10, discount_amount=3000, total=27000 WHERE id=$1",
    )
    .bind(sale)
    .execute(&pool)
    .await
    .unwrap();
    let e = post_sale(&pool, fx.branch, sale, batch, 10, fx.admin)
        .await
        .unwrap_err();
    assert!(e.contains("not approved"), "{e}");
}

// Payments -------------------------------------------------------------------

async fn posted_invoice(pool: &PgPool, fx: &Fx, customer: Uuid, qty: i64) -> Uuid {
    let batch = receive_at_branch(pool, fx, qty, 2000).await;
    let (sale, _) = draft_sale(pool, fx, fx.branch, fx.admin, customer, batch, qty).await;
    post_sale(pool, fx.branch, sale, batch, qty, fx.admin)
        .await
        .unwrap();
    sale
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn payment_settles_debt_across_invoices(pool: PgPool) {
    let fx = setup(&pool).await;
    let a = posted_invoice(&pool, &fx, fx.customer, 10).await; // 30,000
    let b = posted_invoice(&pool, &fx, fx.customer, 5).await; // 15,000
    record_payment(&pool, &fx, fx.customer, 40000, &[(a, 30000), (b, 10000)])
        .await
        .unwrap();
    let debt: Decimal = sqlx::query_scalar("SELECT debt FROM customer_debts WHERE customer_id=$1")
        .bind(fx.customer)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(debt, d(5000));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn payment_rejects_overpayment(pool: PgPool) {
    let fx = setup(&pool).await;
    let a = posted_invoice(&pool, &fx, fx.customer, 10).await;
    let e = record_payment(&pool, &fx, fx.customer, 31000, &[(a, 31000)])
        .await
        .unwrap_err();
    assert!(e.contains("exceeds the invoice balance"), "{e}");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn payment_rejects_other_customers_invoice(pool: PgPool) {
    let fx = setup(&pool).await;
    let other = posted_invoice(&pool, &fx, fx.customer2, 10).await;
    let e = record_payment(&pool, &fx, fx.customer, 1000, &[(other, 1000)])
        .await
        .unwrap_err();
    assert!(e.contains("different customers"), "{e}");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn payment_must_be_fully_allocated(pool: PgPool) {
    let fx = setup(&pool).await;
    let a = posted_invoice(&pool, &fx, fx.customer, 10).await;
    let e = record_payment(&pool, &fx, fx.customer, 20000, &[(a, 15000)])
        .await
        .unwrap_err();
    assert!(e.contains("fully allocated"), "{e}");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn sale_with_live_payment_cannot_be_reversed(pool: PgPool) {
    let fx = setup(&pool).await;
    let a = posted_invoice(&pool, &fx, fx.customer, 10).await;
    record_payment(&pool, &fx, fx.customer, 1000, &[(a, 1000)])
        .await
        .unwrap();
    let e = sqlx::query(
        "INSERT INTO sale_reversals (sale_id,reason,reversed_by) VALUES ($1,'wrong',$2)",
    )
    .bind(a)
    .bind(fx.admin)
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(err_text(e).contains("reverse the payments"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn sale_reversal_restores_stock(pool: PgPool) {
    let fx = setup(&pool).await;
    let batch = receive_at_branch(&pool, &fx, 10, 2000).await;
    let (sale, _) = draft_sale(&pool, &fx, fx.branch, fx.admin, fx.customer, batch, 4).await;
    post_sale(&pool, fx.branch, sale, batch, 4, fx.admin)
        .await
        .unwrap();

    let mut tx = pool.begin().await.unwrap();
    sqlx::query("INSERT INTO sale_reversals (sale_id,reason,reversed_by) VALUES ($1,'wrong',$2)")
        .bind(sale)
        .bind(fx.admin)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE sales SET status='REVERSED' WHERE id=$1")
        .bind(sale)
        .execute(&mut *tx)
        .await
        .unwrap();
    movement(
        &mut tx,
        fx.branch,
        batch,
        "SALE_REVERSAL",
        4,
        "SALE",
        sale,
        fx.admin,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(stock(&pool, fx.branch, batch).await, d(10));
}

// Roles, prices, audit -------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn staff_of_every_role_issue_proformas(pool: PgPool) {
    let fx = setup(&pool).await;
    for (number, issuer) in [("P1", fx.admin), ("P2", fx.marketer)] {
        sqlx::query("INSERT INTO proformas (number,customer_id,issued_by,valid_until) VALUES ($3,$1,$2,now()+interval '30 days')")
            .bind(fx.customer).bind(issuer).bind(number).execute(&pool).await.unwrap();
    }
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn price_periods_cannot_overlap(pool: PgPool) {
    let fx = setup(&pool).await;
    let e = sqlx::query(
        "INSERT INTO product_prices (product_id,price,valid_from,set_by) VALUES ($1,3500,now(),$2)",
    )
    .bind(fx.product)
    .bind(fx.admin)
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(err_text(e).contains("product_prices_no_overlap"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn audit_log_captures_direct_changes_and_is_append_only(pool: PgPool) {
    let fx = setup(&pool).await;
    sqlx::query("UPDATE customers SET location='Rubavu' WHERE id=$1")
        .bind(fx.customer)
        .execute(&pool)
        .await
        .unwrap();
    let new_loc: Option<String> = sqlx::query_scalar(
        "SELECT new_values->>'location' FROM audit_log WHERE table_name='customers' AND action='UPDATE' AND row_id=$1",
    )
    .bind(fx.customer.to_string()).fetch_one(&pool).await.unwrap();
    assert_eq!(new_loc.as_deref(), Some("Rubavu"));
    let e = sqlx::query("DELETE FROM audit_log")
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(err_text(e).contains("not allowed"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn audit_log_never_stores_password_hashes(pool: PgPool) {
    let fx = setup(&pool).await;
    sqlx::query("UPDATE users SET password_hash='secret-hash' WHERE id=$1")
        .bind(fx.admin)
        .execute(&pool)
        .await
        .unwrap();
    let leaked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE new_values::text LIKE '%secret-hash%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(leaked, 0);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn document_numbers_are_sequential_per_year(pool: PgPool) {
    let a: String = sqlx::query_scalar("SELECT next_document_number('INV')")
        .fetch_one(&pool)
        .await
        .unwrap();
    let b: String = sqlx::query_scalar("SELECT next_document_number('INV')")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(a.starts_with("INV-") && a.ends_with("-000001"), "{a}");
    assert!(b.ends_with("-000002"), "{b}");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn managers_require_a_store_and_several_can_share_one(pool: PgPool) {
    let fx = setup(&pool).await;
    sqlx::query(
        "INSERT INTO users (role,store_id,full_name,phone) VALUES ('STORE_MANAGER',$1,'Mgr 2','7')",
    )
    .bind(fx.branch)
    .execute(&pool)
    .await
    .unwrap();
    let e = sqlx::query(
        "INSERT INTO users (role,full_name,phone) VALUES ('STORE_MANAGER','No store','8')",
    )
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(err_text(e).contains("users_manager_has_store"));
}
