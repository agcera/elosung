//! HTTP-level tests for sales, discounts, invoices, payments, debts and expenses.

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
    mgr: String,
    mkt: String,
    main: String,
    branch: String,
    product: String,
    customer: String,
}

fn dec(v: &Value) -> Decimal {
    Decimal::from_str(
        v.as_str()
            .unwrap_or_else(|| panic!("decimal string, got {v}")),
    )
    .unwrap()
}

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_string()
}

/// Main store receives two batches (6 @ 2000, then 4 @ 2500); 5 units of the first batch
/// move to the branch, run by `mgr`. Price is 3000.
async fn setup(pool: PgPool) -> Fx {
    let a = app(pool);
    let admin = admin_token(&a).await;
    let main = main_store(&a).await;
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
    let product = a
        .post(
            "/products",
            &admin,
            json!({ "category_id": id(&cat.body), "sku": "SOCK-1", "name_en": "Socket", "name_rw": "Soketi",
                    "unit": "pc", "price": "3000" }),
        )
        .await;
    let supplier = a
        .post(
            "/suppliers",
            &admin,
            json!({ "company_name": "Supply Co", "contact_person": "Sam", "phone": "0788000000" }),
        )
        .await;
    for (qty, cost, day) in [("6", "2000", "2026-12-01"), ("4", "2500", "2026-12-02")] {
        let res = a
            .post(
                "/purchases",
                &admin,
                json!({ "supplier_id": id(&supplier.body), "purchase_date": day, "arrival_date": day,
                        "items": [{ "product_id": id(&product.body), "qty": qty, "unit_cost": cost }] }),
            )
            .await;
        assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    }
    let (main_id, branch_id) = (id(&main.body), id(&branch.body));
    let t = a
        .post(
            "/transfers",
            &admin,
            json!({ "from_store_id": main_id, "to_store_id": branch_id, "items": [{ "product_id": id(&product.body), "qty": "5" }] }),
        )
        .await;
    assert_eq!(t.status, StatusCode::CREATED, "{:?}", t.body);
    let mgr = staff_token(
        &a,
        &admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(branch_id.parse().unwrap()),
    )
    .await;
    let mkt = staff_token(&a, &admin, "MARKETER", "mkt@example.test", None).await;
    let c = a
        .post("/customers", &admin, json!({ "full_name": "Alice Uwase", "company_name": "Uwase Builders", "phone": "0788111222" }))
        .await;
    Fx {
        customer: id(&c.body),
        product: id(&product.body),
        main: main_id,
        branch: branch_id,
        a,
        admin,
        mgr,
        mkt,
    }
}

async fn draft(fx: &Fx, token: &str, store: &str, qty: &str) -> Value {
    let res = fx
        .a
        .post(
            "/sales",
            token,
            json!({ "customer_id": fx.customer, "store_id": store, "items": [{ "product_id": fx.product, "qty": qty }] }),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    res.body
}

async fn post(fx: &Fx, token: &str, sale: &Value, key: Option<&str>) -> (StatusCode, Value) {
    let headers: Vec<(&str, &str)> = key
        .map(|k| vec![("idempotency-key", k)])
        .unwrap_or_default();
    let res =
        fx.a.call(
            "POST",
            &format!("/sales/{}/post", id(sale)),
            Some(token),
            Some(json!({ "batches_confirmed": true })),
            &headers,
        )
        .await;
    (res.status, res.body)
}

async fn branch_qty(fx: &Fx) -> Decimal {
    let res =
        fx.a.get(&format!("/stock?store_id={}", fx.branch), &fx.admin)
            .await;
    dec(&res.body["items"][0]["quantity"])
}

#[sqlx::test(migrations = "../migrations")]
async fn manager_posts_invoice_from_own_store_once(pool: PgPool) {
    let fx = setup(pool).await;
    let s = draft(&fx, &fx.mgr, &fx.branch, "3").await;
    assert_eq!(s["status"], "DRAFT");
    assert_eq!(s["number"], Value::Null);
    assert_eq!(dec(&s["total"]), d("9000"));
    assert_eq!(dec(&s["items"][0]["batches"][0]["qty"]), d("3"));
    assert!(
        s["items"][0]["batches"][0]
            .get("unit_cost")
            .is_none_or(Value::is_null),
        "cost hidden from managers"
    );

    let (status, body) = post(&fx, &fx.mgr, &s, None).await;
    assert_eq!(body["error"]["code"], Value::Null, "{body}");
    assert_eq!(status, StatusCode::OK);

    let res =
        fx.a.call(
            "POST",
            &format!("/sales/{}/post", id(&s)),
            Some(&fx.mgr),
            Some(json!({ "batches_confirmed": false })),
            &[],
        )
        .await;
    assert_eq!(res.body["error"]["code"], "not_draft");

    let s2 = draft(&fx, &fx.mgr, &fx.branch, "1").await;
    let res =
        fx.a.call(
            "POST",
            &format!("/sales/{}/post", id(&s2)),
            Some(&fx.mgr),
            Some(json!({ "batches_confirmed": false })),
            &[],
        )
        .await;
    assert_eq!(res.body["error"]["code"], "batches_not_confirmed");

    let (status, first) = post(&fx, &fx.mgr, &s2, Some("post-key-0001")).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert!(first["number"].as_str().unwrap().starts_with("INV-"));
    assert_eq!(first["status"], "POSTED");
    assert_eq!(first["payment_state"], "UNPAID");
    let (status, again) = post(&fx, &fx.mgr, &s2, Some("post-key-0001")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again, first, "a retried post replays the stored response");
    assert_eq!(branch_qty(&fx).await, d("1"));

    // The other store's stock and drafts are out of reach.
    let res = fx
        .a
        .post("/sales", &fx.mgr, json!({ "customer_id": fx.customer, "store_id": fx.main, "items": [{ "product_id": fx.product, "qty": "1" }] }))
        .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
    let other = draft(&fx, &fx.admin, &fx.main, "1").await;
    assert_eq!(
        post(&fx, &fx.mgr, &other, None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        fx.a.get("/sales", &fx.mkt).await.status,
        StatusCode::FORBIDDEN
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn draft_takes_oldest_batches_first_and_checks_stock(pool: PgPool) {
    let fx = setup(pool).await;
    // Main holds 1 left of the first batch and 4 of the second.
    let s = draft(&fx, &fx.admin, &fx.main, "3").await;
    let batches = s["items"][0]["batches"].as_array().unwrap();
    assert_eq!(batches.len(), 2);
    assert_eq!(dec(&batches[0]["qty"]), d("1"));
    assert_eq!(dec(&batches[0]["unit_cost"]), d("2000"));
    assert_eq!(dec(&batches[1]["qty"]), d("2"));

    let res = fx
        .a
        .post("/sales", &fx.mgr, json!({ "customer_id": fx.customer, "items": [{ "product_id": fx.product, "qty": "6" }] }))
        .await;
    assert_eq!(res.body["error"]["code"], "insufficient_stock");

    // An explicit batch pick must add up to the line quantity.
    let batch = batches[1]["batch_id"].clone();
    let res = fx
        .a
        .post(
            "/sales",
            &fx.admin,
            json!({ "customer_id": fx.customer, "store_id": fx.main,
                    "items": [{ "product_id": fx.product, "qty": "2", "batches": [{ "batch_id": batch, "qty": "1" }] }] }),
        )
        .await;
    assert_eq!(res.body["error"]["code"], "allocation_mismatch");
    let res = fx
        .a
        .post(
            "/sales",
            &fx.admin,
            json!({ "customer_id": fx.customer, "store_id": fx.main,
                    "items": [{ "product_id": fx.product, "qty": "2", "batches": [{ "batch_id": batch, "qty": "2" }] }] }),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    assert_eq!(res.body["items"][0]["batches"][0]["batch_id"], batch);
}

#[sqlx::test(migrations = "../migrations")]
async fn discount_needs_admin_approval_for_the_current_draft(pool: PgPool) {
    let fx = setup(pool).await;
    let s = draft(&fx, &fx.mgr, &fx.branch, "3").await;
    let path = format!("/sales/{}/discount-requests", id(&s));
    let req =
        fx.a.post(
            &path,
            &fx.mgr,
            json!({ "percent": "10", "reason": "Loyal customer" }),
        )
        .await;
    assert_eq!(req.status, StatusCode::CREATED, "{:?}", req.body);
    assert_eq!(req.body["status"], "PENDING");
    assert_eq!(
        post(&fx, &fx.mgr, &s, None).await.1["error"]["code"],
        "discount_pending"
    );
    assert_eq!(
        fx.a.post(
            &format!("/discount-requests/{}/approve", id(&req.body)),
            &fx.mgr,
            json!({})
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    // Changing the draft invalidates the request.
    let res = fx
        .a
        .call(
            "PUT",
            &format!("/sales/{}", id(&s)),
            Some(&fx.mgr),
            Some(json!({ "customer_id": fx.customer, "items": [{ "product_id": fx.product, "qty": "4" }] })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    assert_eq!(res.body["discount_requests"][0]["status"], "INVALIDATED");

    let req =
        fx.a.post(
            &path,
            &fx.mgr,
            json!({ "percent": "10", "reason": "Loyal customer" }),
        )
        .await;
    let ok =
        fx.a.post(
            &format!("/discount-requests/{}/approve", id(&req.body)),
            &fx.admin,
            json!({}),
        )
        .await;
    assert_eq!(ok.body["status"], "APPROVED", "{:?}", ok.body);
    let pending =
        fx.a.get("/discount-requests?status=APPROVED", &fx.mgr)
            .await;
    assert_eq!(pending.body["total"], 1);

    let (status, inv) = post(&fx, &fx.mgr, &s, None).await;
    assert_eq!(status, StatusCode::OK, "{inv}");
    assert_eq!(dec(&inv["subtotal"]), d("12000"));
    assert_eq!(dec(&inv["discount_percent"]), d("10"));
    assert_eq!(dec(&inv["discount_amount"]), d("1200"));
    assert_eq!(dec(&inv["total"]), d("10800"));
    assert_eq!(dec(&inv["items"][0]["line_total"]), d("10800"));
}

#[sqlx::test(migrations = "../migrations")]
async fn payments_settle_oldest_invoices_and_block_reversal(pool: PgPool) {
    let fx = setup(pool).await;
    let first = post(
        &fx,
        &fx.mgr,
        &draft(&fx, &fx.mgr, &fx.branch, "2").await,
        None,
    )
    .await
    .1;
    let second = post(
        &fx,
        &fx.mgr,
        &draft(&fx, &fx.mgr, &fx.branch, "1").await,
        None,
    )
    .await
    .1;

    let res = pay(&fx, "10000", "pay-key-0001").await;
    assert_eq!(res.body["error"]["code"], "overpayment");

    let res = pay(&fx, "7000", "pay-key-0002").await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    assert!(res.body["number"].as_str().unwrap().starts_with("PAY-"));
    let allocations = res.body["allocations"].as_array().unwrap();
    assert_eq!(allocations.len(), 2);
    assert_eq!(allocations[0]["sale_id"], first["id"]);
    assert_eq!(dec(&allocations[0]["amount"]), d("6000"));
    assert_eq!(dec(&allocations[1]["amount"]), d("1000"));
    let replay = pay(&fx, "7000", "pay-key-0002").await;
    assert_eq!(replay.body["id"], res.body["id"]);
    let reused = pay(&fx, "500", "pay-key-0002").await;
    assert_eq!(reused.body["error"]["code"], "idempotency_mismatch");

    let st =
        fx.a.get(&format!("/customers/{}/statement", fx.customer), &fx.mgr)
            .await;
    assert_eq!(dec(&st.body["debt"]), d("2000"));
    let debts = fx.a.get("/debts", &fx.admin).await;
    assert_eq!(dec(&debts.body["items"][0]["debt"]), d("2000"));
    let inv = fx.a.get(&format!("/sales/{}", id(&second)), &fx.mgr).await;
    assert_eq!(inv.body["payment_state"], "PARTIAL");

    // A paid invoice cannot be reversed until its payments are.
    let reverse = format!("/sales/{}/reverse", id(&first));
    let res =
        fx.a.post(&reverse, &fx.admin, json!({ "reason": "Returned" }))
            .await;
    assert_eq!(res.body["error"]["code"], "reversal_has_payments");
    assert_eq!(
        fx.a.post(
            &format!("/payments/{}/reverse", id(&res_body(&fx, &first).await)),
            &fx.mgr,
            json!({ "reason": "x" })
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let res2 =
        fx.a.post(
            &format!("/payments/{}/reverse", id(&res_body(&fx, &first).await)),
            &fx.admin,
            json!({ "reason": "Bounced" }),
        )
        .await;
    assert_eq!(res2.body["status"], "REVERSED", "{:?}", res2.body);
    let before = branch_qty(&fx).await;
    let res =
        fx.a.post(&reverse, &fx.admin, json!({ "reason": "Returned" }))
            .await;
    assert_eq!(res.body["status"], "REVERSED", "{:?}", res.body);
    assert_eq!(branch_qty(&fx).await, before + d("2"));
    let st =
        fx.a.get(&format!("/customers/{}/statement", fx.customer), &fx.admin)
            .await;
    assert_eq!(dec(&st.body["debt"]), d("3000"));
}

async fn pay(fx: &Fx, amount: &str, key: &str) -> Res {
    let body = json!({ "customer_id": fx.customer, "amount": amount, "method": "MOBILE_MONEY", "external_ref": "MM123" });
    fx.a.call(
        "POST",
        "/payments",
        Some(&fx.mgr),
        Some(body),
        &[("idempotency-key", key)],
    )
    .await
}

/// The payment that settled `sale`.
async fn res_body(fx: &Fx, sale: &Value) -> Value {
    let list =
        fx.a.get(&format!("/payments?customer_id={}", fx.customer), &fx.admin)
            .await;
    for p in list.body["items"].as_array().unwrap() {
        let full =
            fx.a.get(&format!("/payments/{}", id(p)), &fx.admin)
                .await
                .body;
        if full["allocations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["sale_id"] == sale["id"])
        {
            return full;
        }
    }
    panic!("no payment for sale");
}

#[sqlx::test(migrations = "../migrations")]
async fn converting_a_proforma_line_blocks_its_cancellation(pool: PgPool) {
    let fx = setup(pool).await;
    let pf = fx
        .a
        .post("/proformas", &fx.mkt, json!({ "customer_id": fx.customer, "items": [{ "product_id": fx.product, "qty": "2" }] }))
        .await;
    assert_eq!(pf.status, StatusCode::CREATED, "{:?}", pf.body);
    let line = pf.body["lines"][0]["id"].clone();
    let res = fx
        .a
        .post(
            "/sales",
            &fx.mgr,
            json!({ "customer_id": fx.customer, "items": [{ "product_id": fx.product, "qty": "3", "proforma_item_id": line }] }),
        )
        .await;
    assert_eq!(res.body["error"]["code"], "proforma_exceeded");
    let res = fx
        .a
        .post(
            "/sales",
            &fx.mgr,
            json!({ "customer_id": fx.customer, "items": [{ "product_id": fx.product, "qty": "2", "proforma_item_id": line }] }),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    assert_eq!(res.body["items"][0]["proforma_number"], pf.body["number"]);
    assert_eq!(post(&fx, &fx.mgr, &res.body, None).await.0, StatusCode::OK);

    let p =
        fx.a.get(&format!("/proformas/{}", id(&pf.body)), &fx.mkt)
            .await;
    assert_eq!(p.body["status"], "CONVERTED");
    assert!(p.body.get("sales").is_none(), "marketers do not see sales");
    let p =
        fx.a.get(&format!("/proformas/{}", id(&pf.body)), &fx.mgr)
            .await;
    let sales = p.body["sales"].as_array().unwrap();
    assert_eq!(sales.len(), 1);
    assert_eq!(sales[0]["id"], res.body["id"]);
    assert_eq!(sales[0]["status"], "POSTED");
    let cancel =
        fx.a.post(
            &format!("/proformas/{}/cancel", id(&pf.body)),
            &fx.mkt,
            json!({}),
        )
        .await;
    assert_eq!(
        cancel.body["error"]["code"], "proforma_converted",
        "{:?}",
        cancel.body
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn customer_sees_own_invoices_and_pdf_renders(pool: PgPool) {
    let fx = setup(pool).await;
    let s = draft(&fx, &fx.mgr, &fx.branch, "2").await;
    let inv = post(&fx, &fx.mgr, &s, None).await.1;
    let (status, ctype, body) = fx.a.raw(&format!("/sales/{}/pdf", id(&inv)), &fx.mgr).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ctype, "application/pdf");
    assert!(body.starts_with(b"%PDF"));
    if let Ok(dir) = std::env::var("PDF_SAMPLE_DIR") {
        std::fs::write(format!("{dir}/invoice-en.pdf"), &body).unwrap();
        let (_, _, rw) =
            fx.a.raw(&format!("/sales/{}/pdf?lang=rw", id(&inv)), &fx.mgr)
                .await;
        std::fs::write(format!("{dir}/invoice-rw.pdf"), rw).unwrap();
    }
    let draft2 = draft(&fx, &fx.mgr, &fx.branch, "1").await;
    let (status, _, _) =
        fx.a.raw(&format!("/sales/{}/pdf", id(&draft2)), &fx.mgr)
            .await;
    assert_eq!(status, StatusCode::CONFLICT);

    fx.a.patch(
        &format!("/customers/{}", fx.customer),
        &fx.admin,
        json!({ "email": "alice@example.test" }),
    )
    .await;
    fx.a.post(
        &format!("/customers/{}/invite", fx.customer),
        &fx.admin,
        json!({}),
    )
    .await;
    let mail = fx.a.emails_to("alice@example.test").await;
    let pw = "maple-river88-stone";
    fx.a.call(
        "POST",
        "/auth/activate",
        None,
        Some(json!({ "token": token_from_link(&mail[0].text), "password": pw })),
        &[],
    )
    .await;
    let token = fx.a.login("alice@example.test", pw).await.body["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    let me = fx.a.get("/me/statement", &token).await;
    assert_eq!(dec(&me.body["debt"]), d("6000"), "{:?}", me.body);
    assert_eq!(me.body["invoices"].as_array().unwrap().len(), 1);
    assert_eq!(
        fx.a.get(&format!("/sales/{}", id(&inv)), &token)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        fx.a.get(&format!("/sales/{}", id(&draft2)), &token)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        fx.a.raw(&format!("/sales/{}/pdf", id(&inv)), &token)
            .await
            .0,
        StatusCode::OK
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn expenses_post_per_store_and_only_admin_voids(pool: PgPool) {
    let fx = setup(pool).await;
    let cat =
        fx.a.post(
            "/expense-categories",
            &fx.admin,
            json!({ "name_en": "Transport", "name_rw": "Ingendo" }),
        )
        .await;
    assert_eq!(cat.status, StatusCode::CREATED, "{:?}", cat.body);
    assert_eq!(
        fx.a.post(
            "/expense-categories",
            &fx.mgr,
            json!({ "name_en": "Fuel", "name_rw": "Lisansi" })
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let body = json!({ "category_id": id(&cat.body), "amount": "15000", "description": "Delivery to site" });
    let e = fx.a.post("/expenses", &fx.mgr, body.clone()).await;
    assert_eq!(e.status, StatusCode::CREATED, "{:?}", e.body);
    assert!(e.body["number"].as_str().unwrap().starts_with("EXP-"));
    assert_eq!(e.body["store_id"].as_str().unwrap(), fx.branch);
    let mut future = body.clone();
    future["expense_date"] = json!("2099-01-01");
    assert_eq!(
        fx.a.post("/expenses", &fx.mgr, future).await.body["error"]["code"],
        "future_date"
    );
    let mut elsewhere = body.clone();
    elsewhere["store_id"] = json!(fx.main);
    assert_eq!(
        fx.a.post("/expenses", &fx.mgr, elsewhere.clone())
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fx.a.post("/expenses", &fx.admin, elsewhere).await.status,
        StatusCode::CREATED
    );

    let void = format!("/expenses/{}/void", id(&e.body));
    assert_eq!(
        fx.a.post(&void, &fx.mgr, json!({ "reason": "Duplicate" }))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let res =
        fx.a.post(&void, &fx.admin, json!({ "reason": "Duplicate" }))
            .await;
    assert_eq!(res.body["status"], "VOIDED", "{:?}", res.body);
    assert_eq!(
        fx.a.post(&void, &fx.admin, json!({ "reason": "Again" }))
            .await
            .body["error"]["code"],
        "not_posted"
    );

    let mine = fx.a.get("/expenses", &fx.mgr).await;
    assert_eq!(mine.body["total"], 1);
    assert_eq!(dec(&mine.body["posted_total"]), d("0"));
    let all = fx.a.get("/expenses", &fx.admin).await;
    assert_eq!(all.body["total"], 2);
    assert_eq!(dec(&all.body["posted_total"]), d("15000"));
}

#[sqlx::test(migrations = "../migrations")]
async fn concurrent_posts_cannot_oversell(pool: PgPool) {
    let fx = setup(pool).await;
    // The branch holds 5; drafts do not reserve stock, so both drafts of 3 are accepted.
    let s1 = draft(&fx, &fx.mgr, &fx.branch, "3").await;
    let s2 = draft(&fx, &fx.admin, &fx.branch, "3").await;
    let ((st1, b1), (st2, b2)) = tokio::join!(
        post(&fx, &fx.mgr, &s1, Some("race-key-0001")),
        post(&fx, &fx.admin, &s2, Some("race-key-0002")),
    );
    let ok = [st1, st2].iter().filter(|s| **s == StatusCode::OK).count();
    assert_eq!(ok, 1, "exactly one post wins: {b1} / {b2}");
    let loser = if st1 == StatusCode::OK { &b2 } else { &b1 };
    assert!(loser["error"]["code"].is_string(), "{loser}");
    assert_eq!(branch_qty(&fx).await, d("2"));
}

#[sqlx::test(migrations = "../migrations")]
async fn retried_purchase_and_transfer_do_not_duplicate(pool: PgPool) {
    let fx = setup(pool).await;
    let supplier =
        fx.a.post(
            "/suppliers",
            &fx.admin,
            json!({ "company_name": "Retry Co", "contact_person": "Ria", "phone": "0788000001" }),
        )
        .await;
    let purchase = json!({ "supplier_id": id(&supplier.body), "purchase_date": "2026-12-03", "arrival_date": "2026-12-03",
                           "items": [{ "product_id": fx.product, "qty": "2", "unit_cost": "2100" }] });
    let send = |path: &'static str, body: Value, key: &'static str| {
        let fx = &fx;
        async move {
            fx.a.call(
                "POST",
                path,
                Some(&fx.admin),
                Some(body),
                &[("idempotency-key", key)],
            )
            .await
        }
    };
    let main_qty = || async {
        let res =
            fx.a.get(&format!("/stock?store_id={}", fx.main), &fx.admin)
                .await;
        dec(&res.body["items"][0]["quantity"])
    };

    let before = main_qty().await;
    let first = send("/purchases", purchase.clone(), "purchase-key-01").await;
    assert_eq!(first.status, StatusCode::CREATED, "{:?}", first.body);
    let again = send("/purchases", purchase.clone(), "purchase-key-01").await;
    assert_eq!(again.status, StatusCode::CREATED);
    assert_eq!(
        again.body, first.body,
        "a retried purchase replays the stored response"
    );
    assert_eq!(main_qty().await, before + d("2"));
    let mut changed = purchase.clone();
    changed["items"][0]["qty"] = json!("3");
    let reused = send("/purchases", changed, "purchase-key-01").await;
    assert_eq!(reused.body["error"]["code"], "idempotency_mismatch");

    let transfer = json!({ "from_store_id": fx.main, "to_store_id": fx.branch,
                           "items": [{ "product_id": fx.product, "qty": "1" }] });
    let branch_before = branch_qty(&fx).await;
    let first = send("/transfers", transfer.clone(), "transfer-key-01").await;
    assert_eq!(first.status, StatusCode::CREATED, "{:?}", first.body);
    let again = send("/transfers", transfer.clone(), "transfer-key-01").await;
    assert_eq!(
        again.body, first.body,
        "a retried transfer replays the stored response"
    );
    assert_eq!(branch_qty(&fx).await, branch_before + d("1"));
    let reused = send("/purchases", purchase, "transfer-key-01").await;
    assert_eq!(
        reused.body["error"]["code"], "idempotency_mismatch",
        "a key cannot be reused on another endpoint"
    );
}
