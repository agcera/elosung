//! HTTP-level tests for customers, customer logins, proformas and generated PDFs.

mod common;

use std::str::FromStr;

use axum::http::StatusCode;
use common::*;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;

struct Fx {
    a: App,
    admin: String,
    mkt: String,
    mgr: String,
    main: String,
    branch: String,
    product: String,
    unpriced: String,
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
    let main = a
        .post(
            "/stores",
            &admin,
            json!({ "code": "MAIN", "name": "Main", "location": "Kigali", "store_type": "MAIN" }),
        )
        .await;
    let branch = a
        .post("/stores", &admin, json!({ "code": "BR1", "name": "Musanze", "location": "Musanze", "store_type": "BRANCH" }))
        .await;
    let cat = a
        .post(
            "/categories",
            &admin,
            json!({ "name_en": "Electrical", "name_rw": "Amashanyarazi" }),
        )
        .await;
    let product = a
        .post(
            "/products",
            &admin,
            json!({ "category_id": id(&cat.body), "sku": "SOCK-1", "name_en": "Socket", "name_rw": "Soketi",
                    "unit": "pc", "price": "3000" }),
        )
        .await;
    let unpriced = a
        .post(
            "/products",
            &admin,
            json!({ "category_id": id(&cat.body), "sku": "CABLE-1", "name_en": "Cable", "name_rw": "Umugozi", "unit": "m" }),
        )
        .await;
    let supplier = a
        .post(
            "/suppliers",
            &admin,
            json!({ "company_name": "Supply Co", "contact_person": "Sam", "phone": "0788000000" }),
        )
        .await;
    let res = a
        .post(
            "/purchases",
            &admin,
            json!({ "supplier_id": id(&supplier.body), "purchase_date": "2026-12-01", "arrival_date": "2026-12-01",
                    "items": [{ "product_id": id(&product.body), "qty": "10", "unit_cost": "2000" }] }),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    let main_id = id(&main.body);
    let branch_id = id(&branch.body);
    let t = a
        .post(
            "/transfers",
            &admin,
            json!({ "from_store_id": main_id, "to_store_id": branch_id, "items": [{ "product_id": id(&product.body), "qty": "4" }] }),
        )
        .await;
    assert_eq!(t.status, StatusCode::CREATED, "{:?}", t.body);
    let mkt = staff_token(&a, &admin, "MARKETER", "mkt@example.test", None).await;
    let mgr = staff_token(
        &a,
        &admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(branch_id.parse().unwrap()),
    )
    .await;
    Fx {
        product: id(&product.body),
        unpriced: id(&unpriced.body),
        main: main_id,
        branch: branch_id,
        a,
        admin,
        mkt,
        mgr,
    }
}

fn new_customer() -> Value {
    json!({ "full_name": "Alice Uwase", "company_name": "Uwase Builders", "phone": "0788111222", "tin": "100200300" })
}

async fn issue(fx: &Fx, qty: &str) -> Value {
    let res = fx
        .a
        .post("/proformas", &fx.mkt, json!({ "new_customer": new_customer(), "items": [{ "product_id": fx.product, "qty": qty }] }))
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    res.body
}

// Proformas ------------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn marketer_issues_proforma_with_price_and_availability_snapshot(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    let p = issue(&fx, "15").await;
    let number = p["number"].as_str().unwrap();
    assert!(
        number.starts_with("PRO-") && number.ends_with("-000001"),
        "{number}"
    );
    assert_eq!(p["status"], "PENDING");
    assert_eq!(p["customer_name"], "Alice Uwase");
    let line = &p["lines"][0];
    assert_eq!(dec(&line["unit_price"]), Decimal::from(3000));
    assert_eq!(dec(&line["line_total"]), Decimal::from(45000));
    // Availability is the total across stores (6 in main + 4 in the branch).
    assert_eq!(dec(&line["available_qty_at_issue"]), Decimal::from(10));
    assert_eq!(dec(&line["shortage_at_issue"]), Decimal::from(5));
    assert_eq!(dec(&p["total"]), Decimal::from(45000));

    let validity: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM valid_until - issued_at)::float8 / 86400 FROM proformas",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(validity, 30.0);

    // Issuing a quote above stock changes no stock.
    let moved: i64 =
        sqlx::query_scalar("SELECT count(*) FROM stock_movements WHERE ref_type = 'SALE'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(moved, 0);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn later_price_changes_do_not_alter_an_issued_proforma(pool: PgPool) {
    let fx = setup(pool).await;
    let p = issue(&fx, "2").await;
    let res =
        fx.a.post(
            &format!("/products/{}/prices", fx.product),
            &fx.admin,
            json!({ "price": "3500" }),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED);
    let again =
        fx.a.get(&format!("/proformas/{}", id(&p)), &fx.mkt)
            .await
            .body;
    assert_eq!(dec(&again["lines"][0]["unit_price"]), Decimal::from(3000));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn only_marketers_issue_and_each_sees_only_their_own(pool: PgPool) {
    let fx = setup(pool).await;
    let body = json!({ "new_customer": new_customer(), "items": [{ "product_id": fx.product, "qty": "1" }] });
    assert_eq!(
        fx.a.post("/proformas", &fx.admin, body.clone())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fx.a.post("/proformas", &fx.mgr, body).await.status,
        StatusCode::FORBIDDEN
    );

    let p = issue(&fx, "1").await;
    let other = staff_token(&fx.a, &fx.admin, "MARKETER", "mkt2@example.test", None).await;
    assert_eq!(
        fx.a.get(&format!("/proformas/{}", id(&p)), &other)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(fx.a.get("/proformas", &other).await.body["total"], 0);
    assert_eq!(
        fx.a.get(&format!("/proformas/{}", id(&p)), &fx.mgr)
            .await
            .status,
        StatusCode::OK
    );
    let by_tin = fx.a.get("/proformas?q=100200300", &fx.admin).await.body;
    assert_eq!(by_tin["total"], 1);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn proforma_input_is_validated(pool: PgPool) {
    let fx = setup(pool).await;
    let customer = issue(&fx, "1").await["customer_id"].clone();
    let post = |body: Value| fx.a.post("/proformas", &fx.mkt, body);
    let res = post(
        json!({ "customer_id": customer, "items": [{ "product_id": fx.unpriced, "qty": "1" }] }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "no_price");
    let res = post(json!({ "customer_id": customer, "items": [
        { "product_id": fx.product, "qty": "1" }, { "product_id": fx.product, "qty": "2" }] }))
    .await;
    assert_eq!(res.body["error"]["code"], "duplicate_product");
    let res = post(json!({ "items": [{ "product_id": fx.product, "qty": "1" }] })).await;
    assert_eq!(res.body["error"]["code"], "customer_required");
    let res = post(json!({ "customer_id": customer, "valid_days": 0, "items": [{ "product_id": fx.product, "qty": "1" }] })).await;
    assert_eq!(res.body["error"]["code"], "invalid_validity");
    let res = post(
        json!({ "customer_id": customer, "items": [{ "product_id": fx.product, "qty": "-1" }] }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "invalid_quantity");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn issuer_or_admin_can_cancel_once(pool: PgPool) {
    let fx = setup(pool).await;
    let p = issue(&fx, "1").await;
    let path = format!("/proformas/{}/cancel", id(&p));
    let other = staff_token(&fx.a, &fx.admin, "MARKETER", "mkt2@example.test", None).await;
    assert_eq!(
        fx.a.post(&path, &other, json!({})).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        fx.a.post(&path, &fx.mgr, json!({})).await.status,
        StatusCode::FORBIDDEN
    );
    let res = fx.a.post(&path, &fx.mkt, json!({})).await;
    assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    assert_eq!(res.body["status"], "CANCELLED");
    assert_eq!(
        fx.a.post(&path, &fx.admin, json!({})).await.body["error"]["code"],
        "already_cancelled"
    );

    let p2 = fx
        .a
        .post(
            "/proformas",
            &fx.mkt,
            json!({ "customer_id": p["customer_id"], "items": [{ "product_id": fx.product, "qty": "1" }] }),
        )
        .await
        .body;
    let res =
        fx.a.post(
            &format!("/proformas/{}/cancel", id(&p2)),
            &fx.admin,
            json!({}),
        )
        .await;
    assert_eq!(res.body["status"], "CANCELLED");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn past_validity_shows_expired(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    let p = issue(&fx, "1").await;
    // Proformas are immutable except cancellation, so build an old one directly.
    let old: String = sqlx::query_scalar(
        "INSERT INTO proformas (number, customer_id, marketer_id, issued_at, valid_until)
         SELECT 'PRO-2025-000099', customer_id, marketer_id, now() - interval '40 days', now() - interval '10 days'
           FROM proformas WHERE id = $1::uuid RETURNING id::text",
    )
    .bind(id(&p))
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO proforma_items (proforma_id, product_id, price_id, qty, unit_price, line_total, available_qty_at_issue)
         SELECT $1::uuid, product_id, price_id, qty, unit_price, line_total, available_qty_at_issue
           FROM proforma_items WHERE proforma_id = $2::uuid",
    )
    .bind(&old)
    .bind(id(&p))
    .execute(&pool)
    .await
    .unwrap();
    let res = fx.a.get(&format!("/proformas/{old}"), &fx.mkt).await;
    assert_eq!(res.body["status"], "EXPIRED");
    assert_eq!(
        fx.a.get("/proformas?status=EXPIRED", &fx.mkt).await.body["total"],
        1
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn database_rejects_proforma_line_with_wrong_price(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    let p = issue(&fx, "1").await;
    let err = sqlx::query(
        "INSERT INTO proforma_items (proforma_id, product_id, price_id, qty, unit_price, line_total, available_qty_at_issue)
         SELECT proforma_id, $2::uuid, price_id, 1, unit_price, unit_price, 0 FROM proforma_items WHERE proforma_id = $1::uuid",
    )
    .bind(id(&p))
    .bind(&fx.unpriced)
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(err.to_string().contains("price does not match"), "{err}");
}

// PDFs -----------------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn proforma_pdf_renders_in_both_languages(pool: PgPool) {
    let fx = setup(pool).await;
    let en = issue(&fx, "3").await;
    let (status, ctype, body) =
        fx.a.raw(&format!("/proformas/{}/pdf", id(&en)), &fx.mkt)
            .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ctype, "application/pdf");
    assert!(body.starts_with(b"%PDF"));
    if let Ok(dir) = std::env::var("PDF_SAMPLE_DIR") {
        std::fs::write(format!("{dir}/proforma-en.pdf"), &body).unwrap();
    }

    let rw = fx
        .a
        .post(
            "/proformas",
            &fx.mkt,
            json!({ "customer_id": en["customer_id"], "language": "rw", "notes": "Gutanga i Musanze",
                    "items": [{ "product_id": fx.product, "qty": "1" }] }),
        )
        .await;
    let (status, _, body) =
        fx.a.raw(&format!("/proformas/{}/pdf", id(&rw.body)), &fx.mkt)
            .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.starts_with(b"%PDF"));
    if let Ok(dir) = std::env::var("PDF_SAMPLE_DIR") {
        std::fs::write(format!("{dir}/proforma-rw.pdf"), &body).unwrap();
    }

    let other = staff_token(&fx.a, &fx.admin, "MARKETER", "mkt2@example.test", None).await;
    let (status, _, _) =
        fx.a.raw(&format!("/proformas/{}/pdf", id(&en)), &other)
            .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn batch_labels_render_for_admin_and_own_store_manager(pool: PgPool) {
    let fx = setup(pool.clone()).await;
    let purchase: String = sqlx::query_scalar("SELECT id::text FROM purchases")
        .fetch_one(&pool)
        .await
        .unwrap();
    let batch: String = sqlx::query_scalar("SELECT id::text FROM batches")
        .fetch_one(&pool)
        .await
        .unwrap();

    let (status, ctype, body) =
        fx.a.raw(&format!("/purchases/{purchase}/labels?copies=5"), &fx.admin)
            .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ctype, "application/pdf");
    assert!(body.starts_with(b"%PDF"));
    if let Ok(dir) = std::env::var("PDF_SAMPLE_DIR") {
        std::fs::write(format!("{dir}/labels.pdf"), &body).unwrap();
    }
    let (status, _, _) =
        fx.a.raw(&format!("/purchases/{purchase}/labels?copies=0"), &fx.admin)
            .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _, _) =
        fx.a.raw(&format!("/purchases/{purchase}/labels"), &fx.mgr)
            .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // The branch holds this batch (transferred in setup), so its manager may print it.
    let (status, _, body) =
        fx.a.raw(&format!("/stock/batches/{batch}/label"), &fx.mgr)
            .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.starts_with(b"%PDF"));
    let main_mgr = staff_token(
        &fx.a,
        &fx.admin,
        "STORE_MANAGER",
        "mainmgr@example.test",
        Some(fx.main.parse().unwrap()),
    )
    .await;
    let res = fx
        .a
        .post(
            "/transfers",
            &fx.admin,
            json!({ "from_store_id": fx.main, "to_store_id": fx.branch, "items": [{ "batch_id": batch, "qty": "6" }] }),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    let (status, _, _) =
        fx.a.raw(&format!("/stock/batches/{batch}/label"), &main_mgr)
            .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

// Customers ------------------------------------------------------------------

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn customer_profiles_are_searchable_and_tin_is_unique(pool: PgPool) {
    let fx = setup(pool).await;
    let res = fx.a.post("/customers", &fx.mgr, new_customer()).await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    assert_eq!(res.body["login_status"], "NONE");
    assert_eq!(
        fx.a.post("/customers", &fx.mkt, new_customer())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let dup = fx.a.post("/customers", &fx.admin, new_customer()).await;
    assert_eq!(dup.body["error"]["code"], "duplicate");
    for q in ["uwase%20builders", "0788111", "100200300", "alice"] {
        let found = fx.a.get(&format!("/customers?q={q}"), &fx.mkt).await.body;
        assert_eq!(found["total"], 1, "search {q}");
    }
    let missing =
        fx.a.post("/customers", &fx.admin, json!({ "full_name": "No Phone" }))
            .await;
    assert_eq!(missing.body["error"]["field"], "phone");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn customer_with_email_can_be_invited_and_sign_in(pool: PgPool) {
    let fx = setup(pool).await;
    let c = fx.a.post("/customers", &fx.mgr, new_customer()).await.body;
    let invite = format!("/customers/{}/invite", id(&c));
    let res = fx.a.post(&invite, &fx.mgr, json!({})).await;
    assert_eq!(res.body["error"]["code"], "email_required");

    // Adding the email later keeps the same profile.
    let res =
        fx.a.patch(
            &format!("/customers/{}", id(&c)),
            &fx.mgr,
            json!({ "email": "Alice@Example.test" }),
        )
        .await;
    assert_eq!(res.body["email"], "alice@example.test");
    let res = fx.a.post(&invite, &fx.mgr, json!({})).await;
    assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    assert_eq!(res.body["login_status"], "INVITED");
    assert_eq!(res.body["id"], c["id"]);

    let mail = fx.a.emails_to("alice@example.test").await;
    let pw = "maple-river88-stone";
    let res =
        fx.a.call(
            "POST",
            "/auth/activate",
            None,
            Some(json!({ "token": token_from_link(&mail[0].text), "password": pw })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let login = fx.a.login("alice@example.test", pw).await;
    assert_eq!(login.status, StatusCode::OK);
    assert_eq!(login.body["user"]["role"], "CUSTOMER");
    let token = login.body["access_token"].as_str().unwrap();

    let me = fx.a.get("/me/customer", token).await;
    assert_eq!(me.body["id"], c["id"]);
    assert_eq!(me.body["login_status"], "ACTIVE");
    assert_eq!(
        fx.a.get("/customers", token).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fx.a.get("/proformas", token).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fx.a.get("/products", token).await.status,
        StatusCode::FORBIDDEN
    );

    let res =
        fx.a.patch(
            &format!("/customers/{}", id(&c)),
            &fx.admin,
            json!({ "email": "new@example.test" }),
        )
        .await;
    assert_eq!(res.body["error"]["code"], "email_locked");
    assert_eq!(
        fx.a.post(&invite, &fx.admin, json!({})).await.body["error"]["code"],
        "already_active"
    );

    // Deactivating the profile ends the customer's sessions.
    let res =
        fx.a.patch(
            &format!("/customers/{}", id(&c)),
            &fx.admin,
            json!({ "is_active": false }),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(
        fx.a.get("/me/customer", token).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn only_admin_deactivates_customers(pool: PgPool) {
    let fx = setup(pool).await;
    let c = fx.a.post("/customers", &fx.mgr, new_customer()).await.body;
    let res =
        fx.a.patch(
            &format!("/customers/{}", id(&c)),
            &fx.mgr,
            json!({ "is_active": false }),
        )
        .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
}
