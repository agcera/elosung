//! HTTP-level tests for the catalogue, purchasing, transfers, adjustments and stock views.

mod common;

use axum::http::StatusCode;
use common::*;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;
use std::str::FromStr;

struct Fx {
    a: App,
    admin: String,
    main: String,
    branch: String,
    product: String,
    supplier: String,
}

fn dec(v: &Value) -> Decimal {
    Decimal::from_str(
        v.as_str()
            .unwrap_or_else(|| panic!("decimal string, got {v}")),
    )
    .unwrap()
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_string()
}

async fn setup(pool: PgPool) -> Fx {
    let a = app(pool);
    let admin = admin_token(&a).await;
    let main = main_store(&a).await;
    assert_eq!(main.status, StatusCode::CREATED, "{:?}", main.body);
    let branch = a
        .post(
            "/stores",
            &admin,
            json!({ "code": "BR1", "name": "Musanze", "location": "Musanze" }),
        )
        .await;
    let cat = a
        .post(
            "/categories",
            &admin,
            json!({ "name_en": "Electrical", "name_rw": "Amashanyarazi" }),
        )
        .await;
    assert_eq!(cat.status, StatusCode::CREATED, "{:?}", cat.body);
    let product = a
        .post(
            "/products",
            &admin,
            json!({ "category_id": id(&cat.body), "name_en": "Socket", "name_rw": "Soketi",
                    "unit": "pc", "min_stock": "20", "price": "3000" }),
        )
        .await;
    assert_eq!(product.status, StatusCode::CREATED, "{:?}", product.body);
    let supplier = a
        .post(
            "/suppliers",
            &admin,
            json!({ "company_name": "Supply Co", "contact_person": "Sam", "phone": "0788000000" }),
        )
        .await;
    assert_eq!(supplier.status, StatusCode::CREATED, "{:?}", supplier.body);
    Fx {
        main: id(&main.body),
        branch: id(&branch.body),
        product: id(&product.body),
        supplier: id(&supplier.body),
        a,
        admin,
    }
}

async fn purchase(fx: &Fx, qty: &str, unit_cost: &str, extra: &str) -> Value {
    let res = fx
        .a
        .post(
            "/purchases",
            &fx.admin,
            json!({ "supplier_id": fx.supplier, "purchase_date": "2026-12-01",
                    "items": [{ "product_id": fx.product, "qty": qty, "unit_cost": unit_cost, "extra_unit_cost": extra }] }),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    res.body
}

async fn qty_in(fx: &Fx, store: &str) -> Decimal {
    let res =
        fx.a.get(
            &format!("/products/{}?store_id={store}", fx.product),
            &fx.admin,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    dec(&res.body["quantity"])
}

async fn transfer(fx: &Fx, from: &str, to: &str, qty: &str) -> crate::Res {
    fx.a
        .post(
            "/transfers",
            &fx.admin,
            json!({ "from_store_id": from, "to_store_id": to, "items": [{ "product_id": fx.product, "qty": qty }] }),
        )
        .await
}

async fn assert_ledger_consistent(pool: &PgPool) {
    let bad: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_reconciliation")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(bad, 0, "store_stock disagrees with the movement ledger");
}

// Catalogue ------------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn product_needs_a_price_and_a_unique_name(pool: PgPool) {
    let fx = setup(pool).await;
    let p =
        fx.a.get(&format!("/products/{}", fx.product), &fx.admin)
            .await;
    assert_eq!(dec(&p.body["current_price"]), Decimal::from(3000));

    let dup = fx
        .a
        .post(
            "/products",
            &fx.admin,
            json!({ "category_id": p.body["category_id"], "name_en": " socket ", "name_rw": "X", "unit": "pc", "price": "1" }),
        )
        .await;
    assert_eq!(dup.status, StatusCode::CONFLICT);
    assert_eq!(dup.body["error"]["code"], "duplicate");
    let unpriced = fx
        .a
        .post(
            "/products",
            &fx.admin,
            json!({ "category_id": p.body["category_id"], "name_en": "X", "name_rw": "X", "unit": "pc" }),
        )
        .await;
    assert_eq!(unpriced.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(unpriced.body["error"]["field"], "price");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn new_price_closes_the_previous_period(pool: PgPool) {
    let fx = setup(pool).await;
    let path = format!("/products/{}/prices", fx.product);
    let res =
        fx.a.post(&path, &fx.admin, json!({ "price": "3500" }))
            .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);

    let history = fx.a.get(&path, &fx.admin).await.body;
    let rows = history.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows[0]["valid_to"].is_null());
    assert_eq!(rows[1]["valid_to"], rows[0]["valid_from"]);
    let p =
        fx.a.get(&format!("/products/{}", fx.product), &fx.admin)
            .await;
    assert_eq!(dec(&p.body["current_price"]), Decimal::from(3500));

    let past =
        fx.a.post(
            &path,
            &fx.admin,
            json!({ "price": "1", "valid_from": "2020-01-01T00:00:00Z" }),
        )
        .await;
    assert_eq!(past.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(past.body["error"]["code"], "past_date");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn only_admin_edits_catalogue_but_staff_can_read_it(pool: PgPool) {
    let fx = setup(pool).await;
    let mkt = staff_token(&fx.a, &fx.admin, "MARKETER", "mkt@example.test", None).await;
    assert_eq!(fx.a.get("/products", &mkt).await.status, StatusCode::OK);
    let res =
        fx.a.patch(
            &format!("/products/{}", fx.product),
            &mkt,
            json!({ "name_en": "Changed" }),
        )
        .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
    assert_eq!(
        fx.a.get("/suppliers", &mkt).await.status,
        StatusCode::FORBIDDEN
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn supplier_is_readable_by_id_for_admin_only(pool: PgPool) {
    let fx = setup(pool).await;
    let one =
        fx.a.get(&format!("/suppliers/{}", fx.supplier), &fx.admin)
            .await;
    assert_eq!(one.status, StatusCode::OK, "{:?}", one.body);
    assert_eq!(one.body["company_name"], "Supply Co");
    let missing =
        fx.a.get(&format!("/suppliers/{}", uuid::Uuid::now_v7()), &fx.admin)
            .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    let mgr = staff_token(
        &fx.a,
        &fx.admin,
        "STORE_MANAGER",
        "mgr-sup@example.test",
        Some(fx.branch.parse().unwrap()),
    )
    .await;
    assert_eq!(
        fx.a.get(&format!("/suppliers/{}", fx.supplier), &mgr)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
}

// Purchases ------------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn purchase_receives_into_main_with_number_and_landed_cost(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    let p = purchase(&fx, "10", "2000", "50").await;
    assert_eq!(p["status"], "POSTED");
    let number = p["number"].as_str().unwrap();
    assert!(
        number.starts_with("PUR-") && number.ends_with("-000001"),
        "{number}"
    );
    for path in ["/stock/batches", "/stock/movements"] {
        let res = fx.a.get(path, &fx.admin).await;
        assert_eq!(res.body["items"][0]["purchase_number"], number, "{path}");
    }
    assert_eq!(dec(&p["items"][0]["landed_unit_cost"]), Decimal::from(2050));
    assert_eq!(dec(&p["total_cost"]), Decimal::from(20500));

    assert_eq!(qty_in(&fx, &fx.main).await, Decimal::from(10));
    assert_eq!(qty_in(&fx, &fx.branch).await, Decimal::ZERO);
    assert_ledger_consistent(&pool).await;
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn purchase_can_change_the_selling_price_and_defaults_to_today(pool: PgPool) {
    let fx = setup(pool).await;
    let send = |price: &'static str| {
        fx.a.post(
            "/purchases",
            &fx.admin,
            json!({ "supplier_id": fx.supplier,
                    "items": [{ "product_id": fx.product, "qty": "1", "unit_cost": "2000", "selling_price": price }] }),
        )
    };
    let prices = format!("/products/{}/prices", fx.product);
    let same = send("3000").await;
    assert_eq!(same.status, StatusCode::CREATED, "{:?}", same.body);
    assert!(same.body["purchase_date"].is_string());
    assert_eq!(
        fx.a.get(&prices, &fx.admin)
            .await
            .body
            .as_array()
            .unwrap()
            .len(),
        1,
        "an unchanged price opens no new period"
    );
    let raised = send("3600").await;
    assert_eq!(raised.status, StatusCode::CREATED, "{:?}", raised.body);
    let p =
        fx.a.get(&format!("/products/{}", fx.product), &fx.admin)
            .await;
    assert_eq!(dec(&p.body["current_price"]), Decimal::from(3600));

    let bad = send("0").await;
    assert_eq!(bad.body["error"]["code"], "invalid_price");
    let list = fx.a.get("/purchases", &fx.admin).await;
    assert_eq!(list.body["total"], 2, "a refused price saves no purchase");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn purchase_validation_rejects_bad_input(pool: PgPool) {
    let fx = setup(pool).await;
    let empty =
        fx.a.post(
            "/purchases",
            &fx.admin,
            json!({ "supplier_id": fx.supplier, "purchase_date": "2026-12-01", "items": [] }),
        )
        .await;
    assert_eq!(empty.body["error"]["code"], "purchase_empty");
    let zero =
        fx.a.post(
            "/purchases",
            &fx.admin,
            json!({ "supplier_id": fx.supplier, "purchase_date": "2026-12-01",
                    "items": [{ "product_id": fx.product, "qty": "0", "unit_cost": "1" }] }),
        )
        .await;
    assert_eq!(zero.body["error"]["code"], "invalid_quantity");
    let twice =
        fx.a.post(
            "/purchases",
            &fx.admin,
            json!({ "supplier_id": fx.supplier, "purchase_date": "2026-12-01",
                    "items": [{ "product_id": fx.product, "qty": "1", "unit_cost": "1" },
                              { "product_id": fx.product, "qty": "2", "unit_cost": "3" }] }),
        )
        .await;
    assert_eq!(twice.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(twice.body["error"]["code"], "duplicate_product");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn reversing_a_purchase_removes_its_stock_unless_already_moved(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    let first = purchase(&fx, "10", "2000", "0").await;
    let res =
        fx.a.post(
            &format!("/purchases/{}/reverse", id(&first)),
            &fx.admin,
            json!({ "reason": "wrong supplier" }),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    assert_eq!(res.body["status"], "REVERSED");
    assert_eq!(qty_in(&fx, &fx.main).await, Decimal::ZERO);

    let again =
        fx.a.post(
            &format!("/purchases/{}/reverse", id(&first)),
            &fx.admin,
            json!({ "reason": "x" }),
        )
        .await;
    assert_eq!(again.body["error"]["code"], "not_posted");

    let second = purchase(&fx, "10", "2000", "0").await;
    let detail = |id: String| {
        let (a, admin) = (&fx.a, fx.admin.clone());
        async move { a.get(&format!("/purchases/{id}"), &admin).await.body }
    };
    assert_eq!(detail(id(&second)).await["reversal_block"], Value::Null);
    let moved = transfer(&fx, &fx.main, &fx.branch, "4").await;
    assert_eq!(moved.status, StatusCode::CREATED);
    assert_eq!(detail(id(&second)).await["reversal_block"], "stock_used");
    let tr =
        fx.a.get(&format!("/transfers/{}", id(&moved.body)), &fx.admin)
            .await;
    assert_eq!(tr.body["reversal_block"], Value::Null);
    let blocked =
        fx.a.post(
            &format!("/purchases/{}/reverse", id(&second)),
            &fx.admin,
            json!({ "reason": "late" }),
        )
        .await;
    assert_eq!(blocked.status, StatusCode::CONFLICT);
    assert_eq!(blocked.body["error"]["code"], "insufficient_stock");
    assert_eq!(qty_in(&fx, &fx.main).await, Decimal::from(6));
    assert_ledger_consistent(&pool).await;
}

// Transfers ------------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn transfer_takes_oldest_batches_first(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    let old = purchase(&fx, "10", "2000", "0").await;
    let new = purchase(&fx, "10", "2100", "0").await;
    let res = transfer(&fx, &fx.main, &fx.branch, "15").await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    assert!(res.body["number"].as_str().unwrap().starts_with("TRF-"));

    let items = res.body["items"].as_array().unwrap();
    let qty_of = |batch: &Value| {
        items
            .iter()
            .find(|i| i["batch_id"] == batch["items"][0]["id"])
            .map(|i| dec(&i["qty"]))
    };
    assert_eq!(qty_of(&old), Some(Decimal::from(10)));
    assert_eq!(qty_of(&new), Some(Decimal::from(5)));
    assert_eq!(qty_in(&fx, &fx.main).await, Decimal::from(5));
    assert_eq!(qty_in(&fx, &fx.branch).await, Decimal::from(15));

    // Any direction: branch back to main.
    assert_eq!(
        transfer(&fx, &fx.branch, &fx.main, "3").await.status,
        StatusCode::CREATED
    );
    assert_eq!(qty_in(&fx, &fx.branch).await, Decimal::from(12));
    assert_ledger_consistent(&pool).await;
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn transfer_beyond_available_stock_changes_nothing(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    purchase(&fx, "5", "2000", "0").await;
    let res = transfer(&fx, &fx.main, &fx.branch, "6").await;
    assert_eq!(res.status, StatusCode::CONFLICT);
    assert_eq!(res.body["error"]["code"], "insufficient_stock");
    let same = transfer(&fx, &fx.main, &fx.main, "1").await;
    assert_eq!(same.body["error"]["code"], "same_store");
    assert_eq!(qty_in(&fx, &fx.main).await, Decimal::from(5));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM transfers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn reversing_a_transfer_moves_stock_back_unless_it_was_used(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    purchase(&fx, "10", "2000", "0").await;
    let out = transfer(&fx, &fx.main, &fx.branch, "6").await;
    assert_eq!(out.status, StatusCode::CREATED, "{:?}", out.body);
    let back = transfer(&fx, &fx.branch, &fx.main, "4").await;
    assert_eq!(back.status, StatusCode::CREATED, "{:?}", back.body);
    let reverse = |t: &Value, reason: &str| {
        let path = format!("/transfers/{}/reverse", id(t));
        let body = json!({ "reason": reason });
        let a = &fx.a;
        let admin = fx.admin.clone();
        async move { a.post(&path, &admin, body).await }
    };

    let no_reason = reverse(&out.body, " ").await;
    assert_eq!(no_reason.status, StatusCode::UNPROCESSABLE_ENTITY);
    let block = |t: &Value| {
        let path = format!("/transfers/{}", id(t));
        let (a, admin) = (&fx.a, fx.admin.clone());
        async move { a.get(&path, &admin).await.body["reversal_block"].clone() }
    };
    assert_eq!(block(&out.body).await, "stock_used");
    assert_eq!(block(&back.body).await, Value::Null);
    let blocked = reverse(&out.body, "wrong store").await;
    assert_eq!(blocked.status, StatusCode::CONFLICT, "{:?}", blocked.body);
    assert_eq!(blocked.body["error"]["code"], "insufficient_stock");

    let undone = reverse(&back.body, "sent by mistake").await;
    assert_eq!(undone.status, StatusCode::OK, "{:?}", undone.body);
    assert_eq!(undone.body["status"], "REVERSED");
    assert_eq!(undone.body["reversal_reason"], "sent by mistake");
    assert_eq!(qty_in(&fx, &fx.branch).await, Decimal::from(6));

    let first = reverse(&out.body, "wrong store").await;
    assert_eq!(first.status, StatusCode::OK, "{:?}", first.body);
    assert_eq!(qty_in(&fx, &fx.branch).await, Decimal::ZERO);
    assert_eq!(qty_in(&fx, &fx.main).await, Decimal::from(10));
    let again = reverse(&out.body, "again").await;
    assert_eq!(again.body["error"]["code"], "not_posted");
    assert_ledger_consistent(&pool).await;

    let manager = staff_token(
        &fx.a,
        &fx.admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(fx.branch.parse().unwrap()),
    )
    .await;
    let res =
        fx.a.post(
            &format!("/transfers/{}/reverse", id(&back.body)),
            &manager,
            json!({ "reason": "x" }),
        )
        .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn only_admin_transfers(pool: PgPool) {
    let fx = setup(pool).await;
    purchase(&fx, "5", "2000", "0").await;
    let mgr = staff_token(
        &fx.a,
        &fx.admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(fx.branch.parse().unwrap()),
    )
    .await;
    let res = fx
        .a
        .post(
            "/transfers",
            &mgr,
            json!({ "from_store_id": fx.main, "to_store_id": fx.branch, "items": [{ "product_id": fx.product, "qty": "1" }] }),
        )
        .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
}

// Store scoping --------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn manager_sees_only_their_store_and_no_costs(pool: PgPool) {
    let fx = setup(pool).await;
    purchase(&fx, "10", "2000", "0").await;
    transfer(&fx, &fx.main, &fx.branch, "4").await;
    let mgr = staff_token(
        &fx.a,
        &fx.admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(fx.branch.parse().unwrap()),
    )
    .await;
    let mkt = staff_token(&fx.a, &fx.admin, "MARKETER", "mkt@example.test", None).await;

    assert_eq!(
        fx.a.get(&format!("/stock?store_id={}", fx.main), &mgr)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let stock = fx.a.get("/stock", &mgr).await.body;
    assert_eq!(stock["total"], 1);
    assert_eq!(stock["items"][0]["store_id"], fx.branch);
    assert_eq!(dec(&stock["items"][0]["quantity"]), Decimal::from(4));
    assert_eq!(stock["items"][0]["low_stock"], true);

    let batches = fx.a.get("/stock/batches", &mgr).await.body;
    assert!(batches["items"][0]["landed_unit_cost"].is_null());
    let admin_batches =
        fx.a.get(&format!("/stock/batches?store_id={}", fx.branch), &fx.admin)
            .await
            .body;
    assert_eq!(
        dec(&admin_batches["items"][0]["landed_unit_cost"]),
        Decimal::from(2000)
    );

    let product_as_mgr =
        fx.a.get(&format!("/products/{}", fx.product), &mgr)
            .await
            .body;
    assert_eq!(dec(&product_as_mgr["quantity"]), Decimal::from(4));
    let product_as_mkt =
        fx.a.get(&format!("/products/{}", fx.product), &mkt)
            .await
            .body;
    assert_eq!(dec(&product_as_mkt["quantity"]), Decimal::from(10));

    assert_eq!(
        fx.a.get("/purchases", &mgr).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(fx.a.get("/stock", &mkt).await.status, StatusCode::FORBIDDEN);
    let stores = fx.a.get("/stores", &mgr).await.body;
    assert_eq!(stores.as_array().unwrap().len(), 1);
    let movements = fx.a.get("/stock/movements", &mgr).await.body;
    assert_eq!(movements["total"], 1);
    assert_eq!(movements["items"][0]["movement_type"], "TRANSFER_IN");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn stock_and_transfer_lists_filter(pool: PgPool) {
    let fx = setup(pool).await;
    purchase(&fx, "10", "2000", "0").await;
    let other =
        fx.a.post(
            "/stores",
            &fx.admin,
            json!({ "code": "BR2", "name": "Huye", "location": "Huye" }),
        )
        .await
        .body["id"]
            .as_str()
            .unwrap()
            .to_string();
    transfer(&fx, &fx.main, &fx.branch, "4").await;
    transfer(&fx, &fx.main, &other, "2").await;

    let total = async |path: String| fx.a.get(&path, &fx.admin).await.body["total"].clone();
    let all = fx.a.get("/transfers", &fx.admin).await.body;
    assert_eq!(all["total"], 2);
    assert_eq!(all["items"][0]["from_main"], true);
    assert_eq!(all["items"][0]["to_main"], false);
    assert_eq!(total(format!("/transfers?store_ids={other}")).await, 1);
    assert_eq!(
        total(format!("/transfers?store_ids={other},{}", fx.branch)).await,
        2
    );
    assert_eq!(
        fx.a.get("/transfers?store_ids=x", &fx.admin).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mgr = staff_token(
        &fx.a,
        &fx.admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(fx.branch.parse().unwrap()),
    )
    .await;
    let theirs =
        fx.a.get(&format!("/transfers?store_ids={other}"), &mgr)
            .await;
    assert_eq!(theirs.body["total"], 0, "managers stay in their own store");

    let batches = fx.a.get("/stock/batches", &fx.admin).await.body;
    assert_eq!(batches["total"], 3);
    let number = batches["items"][0]["purchase_number"].as_str().unwrap();
    assert_eq!(total(format!("/stock/batches?q={number}")).await, 3);
    assert_eq!(total("/stock/batches?q=PUR-1999".into()).await, 0);
    assert_eq!(total("/stock?q=no-such-product".into()).await, 0);
}

// Adjustments ----------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn adjustments_need_admin_reason_and_available_stock(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    let p = purchase(&fx, "10", "2000", "0").await;
    let batch = p["items"][0]["id"].as_str().unwrap();

    let no_reason =
        fx.a.post(
            "/stock/adjustments",
            &fx.admin,
            json!({ "store_id": fx.main, "batch_id": batch, "qty_change": "-1", "reason": " " }),
        )
        .await;
    assert_eq!(no_reason.status, StatusCode::UNPROCESSABLE_ENTITY);
    let too_much = fx
        .a
        .post("/stock/adjustments", &fx.admin, json!({ "store_id": fx.main, "batch_id": batch, "qty_change": "-11", "reason": "lost" }))
        .await;
    assert_eq!(too_much.body["error"]["code"], "insufficient_stock");
    let ok = fx
        .a
        .post("/stock/adjustments", &fx.admin, json!({ "store_id": fx.main, "batch_id": batch, "qty_change": "-2", "reason": "damaged in storage" }))
        .await;
    assert_eq!(ok.status, StatusCode::CREATED, "{:?}", ok.body);
    assert_eq!(ok.body["movement_type"], "ADJUSTMENT");
    assert_eq!(dec(&ok.body["balance_after"]), Decimal::from(8));
    assert_eq!(ok.body["reason"], "damaged in storage");

    let mgr = staff_token(
        &fx.a,
        &fx.admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(fx.main.parse().unwrap()),
    )
    .await;
    let res =
        fx.a.post(
            "/stock/adjustments",
            &mgr,
            json!({ "store_id": fx.main, "batch_id": batch, "qty_change": "1", "reason": "found" }),
        )
        .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
    assert_ledger_consistent(&pool).await;
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn store_with_stock_cannot_be_deactivated(pool: PgPool) {
    let fx = setup(pool).await;
    purchase(&fx, "1", "2000", "0").await;
    let deactivate = |store: String| {
        let a = &fx.a;
        let admin = fx.admin.clone();
        async move {
            a.patch(
                &format!("/stores/{store}"),
                &admin,
                json!({ "is_active": false }),
            )
            .await
        }
    };
    let main = deactivate(fx.main.clone()).await;
    assert_eq!(main.status, StatusCode::CONFLICT);
    assert_eq!(main.body["error"]["code"], "main_store_locked");
    assert_eq!(
        transfer(&fx, &fx.main, &fx.branch, "1").await.status,
        StatusCode::CREATED
    );
    let res = deactivate(fx.branch.clone()).await;
    assert_eq!(res.status, StatusCode::CONFLICT);
    assert_eq!(res.body["error"]["code"], "store_has_stock");
    assert_eq!(
        transfer(&fx, &fx.branch, &fx.main, "1").await.status,
        StatusCode::CREATED
    );
    let ok =
        fx.a.patch(
            &format!("/stores/{}", fx.branch),
            &fx.admin,
            json!({ "is_active": false }),
        )
        .await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(ok.body["is_active"], false);
}
