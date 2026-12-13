//! One business scenario with a row in every table, built through the API: stores, staff of every
//! role, a signed-in customer, stock, a transfer, a proforma, drafts, posted and reversed sales,
//! payments, a discount request, expenses, an adjustment, a product picture and a quote request.
#![allow(dead_code)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::common::*;

pub struct Scenario {
    pub a: App,
    pub admin: String,
    pub mgr: String,
    pub mkt: String,
    pub cust: String,
    pub main: String,
    pub branch: String,
    pub category: String,
    pub product: String,
    pub supplier: String,
    pub purchase: String,
    pub batch: String,
    pub transfer: String,
    pub customer: String,
    pub proforma: String,
    pub draft: String,
    pub posted: String,
    pub reversed_sale: String,
    pub discount: String,
    pub payment: String,
    pub expense_category: String,
    pub expense: String,
    pub quote_request: String,
    pub mgr_user: String,
    pub attachment: String,
}

pub fn id(v: &Value) -> String {
    v["id"]
        .as_str()
        .unwrap_or_else(|| panic!("no id in {v}"))
        .to_string()
}

fn created(res: &Res) -> Value {
    assert!(
        res.status == StatusCode::CREATED || res.status == StatusCode::OK,
        "{} {:?}",
        res.status,
        res.body
    );
    res.body.clone()
}

pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

pub async fn scenario(pool: PgPool) -> Scenario {
    let a = app(pool);
    let admin = admin_token(&a).await;
    let post = |path: &'static str, token: &str, body: Value| {
        let (a, t) = (&a, token.to_string());
        async move { created(&a.post(path, &t, body).await) }
    };
    let main = post(
        "/stores",
        &admin,
        json!({ "code": "MAIN", "name": "Main", "location": "Kigali", "store_type": "MAIN" }),
    )
    .await;
    let branch = post(
        "/stores",
        &admin,
        json!({ "code": "BR1", "name": "Musanze", "location": "Musanze", "store_type": "BRANCH" }),
    )
    .await;
    let (main, branch) = (id(&main), id(&branch));
    let category = id(&post(
        "/categories",
        &admin,
        json!({ "name_en": "Electrical", "name_rw": "Amashanyarazi" }),
    )
    .await);
    let product = id(&post(
        "/products",
        &admin,
        json!({ "category_id": category, "sku": "SOCK-1", "name_en": "Socket", "name_rw": "Soketi",
                "unit": "pc", "min_stock": "2", "price": "3000" }),
    )
    .await);
    let img = a
        .send_bytes(
            "PUT",
            &format!("/products/{product}/image"),
            &admin,
            "image/png",
            PNG.to_vec(),
        )
        .await;
    assert_eq!(img.status, StatusCode::OK, "{:?}", img.body);
    let supplier = id(&post(
        "/suppliers",
        &admin,
        json!({ "company_name": "Supply Co", "contact_person": "Sam", "phone": "0788000000" }),
    )
    .await);
    let purchase = post(
        "/purchases",
        &admin,
        json!({ "supplier_id": supplier, "purchase_date": "2026-12-01", "arrival_date": "2026-12-02",
                "items": [{ "product_id": product, "qty": "20", "unit_cost": "2000", "extra_cost": "100" }] }),
    )
    .await;
    let batch = id(&purchase["items"][0]);
    let purchase = id(&purchase);
    let transfer = id(&post(
        "/transfers",
        &admin,
        json!({ "from_store_id": main, "to_store_id": branch, "items": [{ "product_id": product, "qty": "12" }] }),
    )
    .await);
    created(
        &a.post(
            "/stock/adjustments",
            &admin,
            json!({ "store_id": main, "batch_id": batch, "qty_change": "-1", "reason": "Damaged" }),
        )
        .await,
    );

    let mgr = staff_token(
        &a,
        &admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(branch.parse().unwrap()),
    )
    .await;
    let mkt = staff_token(&a, &admin, "MARKETER", "mkt@example.test", None).await;
    let users = a.get("/users?role=STORE_MANAGER", &admin).await;
    let mgr_user = id(&users.body["items"][0]);

    let customer = id(&post(
        "/customers",
        &mgr,
        json!({ "full_name": "Alice Uwase", "company_name": "Uwase Builders", "phone": "0788111222",
                "email": "alice@example.test" }),
    )
    .await);
    let invite = a
        .post(&format!("/customers/{customer}/invite"), &mgr, json!({}))
        .await;
    assert!(invite.status.is_success(), "{:?}", invite.body);
    let mail = a.emails_to("alice@example.test").await;
    let pw = "maple-river88-stone";
    let res = a
        .call(
            "POST",
            "/auth/activate",
            None,
            Some(json!({ "token": token_from_link(&mail[0].text), "password": pw })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{:?}", res.body);
    let cust = a.login("alice@example.test", pw).await.body["access_token"]
        .as_str()
        .unwrap()
        .to_string();

    let proforma = id(&post(
        "/proformas",
        &mkt,
        json!({ "customer_id": customer, "items": [{ "product_id": product, "qty": "4" }] }),
    )
    .await);

    let sale = |qty: &'static str| {
        let (a, mgr, customer, branch, product) = (&a, &mgr, &customer, &branch, &product);
        async move {
            id(&created(
                &a.post(
                    "/sales",
                    mgr,
                    json!({ "customer_id": customer, "store_id": branch, "items": [{ "product_id": product, "qty": qty }] }),
                )
                .await,
            ))
        }
    };
    let post_sale = |sale: String, key: &'static str| {
        let (a, mgr) = (&a, &mgr);
        async move {
            let res = a
                .call(
                    "POST",
                    &format!("/sales/{sale}/post"),
                    Some(mgr),
                    Some(json!({ "batches_confirmed": true })),
                    &[("idempotency-key", key)],
                )
                .await;
            created(&res);
        }
    };
    let posted = sale("3").await;
    post_sale(posted.clone(), "post-sale-0001").await;
    let reversed_sale = sale("1").await;
    post_sale(reversed_sale.clone(), "post-sale-0002").await;
    created(
        &a.post(
            &format!("/sales/{reversed_sale}/reverse"),
            &admin,
            json!({ "reason": "Entered twice" }),
        )
        .await,
    );
    let draft = sale("2").await;
    let discount = id(&created(
        &a.post(
            &format!("/sales/{draft}/discount-requests"),
            &mgr,
            json!({ "percent": "5", "reason": "Loyal customer" }),
        )
        .await,
    ));

    let pay = |amount: &'static str, key: &'static str| {
        let (a, mgr, customer) = (&a, &mgr, &customer);
        async move {
            id(&created(
                &a.call(
                    "POST",
                    "/payments",
                    Some(mgr),
                    Some(json!({ "customer_id": customer, "amount": amount, "method": "CASH" })),
                    &[("idempotency-key", key)],
                )
                .await,
            ))
        }
    };
    let bounced = pay("1000", "payment-key-0001").await;
    created(
        &a.post(
            &format!("/payments/{bounced}/reverse"),
            &admin,
            json!({ "reason": "Bounced" }),
        )
        .await,
    );
    let payment = pay("2000", "payment-key-0002").await;

    let expense_category = id(&post(
        "/expense-categories",
        &admin,
        json!({ "name_en": "Fuel", "name_rw": "Lisansi" }),
    )
    .await);
    let expense = id(&post(
        "/expenses",
        &mgr,
        json!({ "category_id": expense_category, "amount": "15000", "description": "Delivery to site" }),
    )
    .await);
    let quote_request = id(&created(
        &a.call(
            "POST",
            "/public/quote-requests",
            None,
            Some(json!({ "name": "Ann", "phone": "0788123456", "items": [{ "product_id": product, "qty": "3" }] })),
            &[],
        )
        .await,
    ));
    let attachment = id(&created(
        &a.send_bytes(
            "POST",
            &format!("/purchases/{purchase}/attachments?file_name=bill.pdf"),
            &admin,
            "application/pdf",
            b"%PDF-1.7 supplier bill".to_vec(),
        )
        .await,
    ));
    // Downloads archive the issued copies, so document_archives has rows of both kinds.
    for path in [
        format!("/sales/{posted}/pdf"),
        format!("/proformas/{proforma}/pdf"),
    ] {
        assert_eq!(a.get(&path, &admin).await.status, StatusCode::OK, "{path}");
    }

    Scenario {
        a,
        admin,
        mgr,
        mkt,
        cust,
        main,
        branch,
        category,
        product,
        supplier,
        purchase,
        batch,
        transfer,
        customer,
        proforma,
        draft,
        posted,
        reversed_sale,
        discount,
        payment,
        expense_category,
        expense,
        quote_request,
        mgr_user,
        attachment,
    }
}
