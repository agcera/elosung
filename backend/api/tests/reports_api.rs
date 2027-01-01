//! HTTP-level tests for reports, exports and dashboards.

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
    other: String,
    branch: String,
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

/// Two batches (6 @ 2000, 4 @ 2500), 5 of the first moved to the branch, price 3000.
/// Posted today: branch sells 2 (cost 4000), a second branch sells 1 (cost 2000); branch expense 500;
/// the customer pays 1000.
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
            json!({ "category_id": id(&cat.body), "name_en": "Socket", "name_rw": "Soketi",
                    "unit": "pc", "price": "3000", "min_stock": "5" }),
        )
        .await;
    let product = id(&product.body);
    let supplier = a
        .post(
            "/suppliers",
            &admin,
            json!({ "company_name": "Supply Co", "contact_person": "Sam", "phone": "0788000000" }),
        )
        .await;
    // Dated today, because reports cover the current month unless asked otherwise.
    for (qty, cost) in [("6", "2000"), ("4", "2500")] {
        let res = a
            .post(
                "/purchases",
                &admin,
                json!({ "supplier_id": id(&supplier.body), "purchase_date": kigali_today(),
                        "items": [{ "product_id": product, "qty": qty, "unit_cost": cost }] }),
            )
            .await;
        assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    }
    let (main, branch) = (id(&main.body), id(&branch.body));
    let other = id(&a
        .post(
            "/stores",
            &admin,
            json!({ "code": "BR2", "name": "Huye", "location": "Huye" }),
        )
        .await
        .body);
    for to in [&branch, &other] {
        let t = a
            .post(
                "/transfers",
                &admin,
                json!({ "from_store_id": main, "to_store_id": to, "items": [{ "product_id": product, "qty": "5" }] }),
            )
            .await;
        assert_eq!(t.status, StatusCode::CREATED, "{:?}", t.body);
    }
    let mgr = staff_token(
        &a,
        &admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(branch.parse().unwrap()),
    )
    .await;
    let mkt = staff_token(&a, &admin, "MARKETER", "mkt@example.test", None).await;
    let customer = id(&a
        .post(
            "/customers",
            &admin,
            json!({ "full_name": "Alice Uwase", "phone": "0788111222" }),
        )
        .await
        .body);

    for (token, store, qty) in [(&mgr, &branch, "2"), (&admin, &other, "1")] {
        let s = a
            .post("/sales", token, json!({ "customer_id": customer, "store_id": store, "items": [{ "product_id": product, "qty": qty }] }))
            .await;
        let res = post_on_credit(&a, token, &id(&s.body), None).await;
        assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    }
    let cat = a
        .post(
            "/expense-categories",
            &admin,
            json!({ "name_en": "Transport", "name_rw": "Ingendo" }),
        )
        .await;
    let e = a
        .post(
            "/expenses",
            &mgr,
            json!({ "category_id": id(&cat.body), "amount": "500", "description": "Moto" }),
        )
        .await;
    assert_eq!(e.status, StatusCode::CREATED, "{:?}", e.body);
    let p = a
        .post(
            "/payments",
            &mgr,
            payment(&customer, "CASH", "1000", "8000"),
        )
        .await;
    assert_eq!(p.status, StatusCode::CREATED, "{:?}", p.body);
    a.post(
        "/proformas",
        &mkt,
        json!({ "customer_id": customer, "items": [{ "product_id": product, "qty": "1" }] }),
    )
    .await;
    Fx {
        a,
        admin,
        mgr,
        mkt,
        other,
        branch,
    }
}

#[sqlx::test(migrations = "../migrations")]
async fn profit_subtracts_batch_cost_and_expenses_for_admin_only(pool: PgPool) {
    let fx = setup(pool).await;
    let r = fx.a.get("/reports/profit", &fx.admin).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["rows"].as_array().unwrap().len(), 2);
    let t = &r.body["totals"];
    assert_eq!(dec(&t["revenue"]), d("9000"));
    assert_eq!(dec(&t["cost"]), d("6000"));
    assert_eq!(dec(&t["gross_profit"]), d("3000"));
    assert_eq!(dec(&t["expenses"]), d("500"));
    assert_eq!(dec(&t["net_profit"]), d("2500"));

    let by_product =
        fx.a.get("/reports/profit?group_by=product", &fx.admin)
            .await;
    assert_eq!(dec(&by_product.body["rows"][0]["qty"]), d("3"));
    assert_eq!(dec(&by_product.body["rows"][0]["gross_profit"]), d("3000"));
    let branch_only =
        fx.a.get(
            &format!("/reports/profit?store_id={}", fx.branch),
            &fx.admin,
        )
        .await;
    assert_eq!(dec(&branch_only.body["totals"]["net_profit"]), d("1500"));

    assert_eq!(
        fx.a.get("/reports/profit", &fx.mgr).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fx.a.get("/reports/profit?group_by=week", &fx.admin)
            .await
            .body["error"]["code"],
        "invalid_group"
    );
    assert_eq!(
        fx.a.get("/reports/profit?from=2026-12-10&to=2026-12-01", &fx.admin)
            .await
            .body["error"]["code"],
        "invalid_period"
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn managers_see_only_their_store_and_no_cost(pool: PgPool) {
    let fx = setup(pool).await;
    let mine = fx.a.get("/reports/sales?group_by=store", &fx.mgr).await;
    assert_eq!(
        mine.body["rows"].as_array().unwrap().len(),
        1,
        "{:?}",
        mine.body
    );
    assert_eq!(mine.body["rows"][0]["store"], "Musanze");
    assert_eq!(dec(&mine.body["totals"]["net"]), d("6000"));
    assert_eq!(
        fx.a.get(&format!("/reports/sales?store_id={}", fx.other), &fx.mgr)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let all = fx.a.get("/reports/sales?group_by=product", &fx.admin).await;
    assert_eq!(dec(&all.body["rows"][0]["qty"]), d("3"));
    assert_eq!(dec(&all.body["totals"]["net"]), d("9000"));

    let stock = fx.a.get("/reports/stock", &fx.mgr).await;
    let keys: Vec<_> = stock.body["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].clone())
        .collect();
    assert!(!keys.contains(&json!("cost_value")));
    assert_eq!(dec(&stock.body["rows"][0]["quantity"]), d("3"));
    assert_eq!(stock.body["rows"][0]["status"], "LOW");
    let stock = fx.a.get("/reports/stock", &fx.admin).await;
    // Second branch: 4 @ 2500; branch: 3 @ 2000.
    assert_eq!(dec(&stock.body["rows"][0]["quantity"]), d("7"));
    assert_eq!(dec(&stock.body["totals"]["cost_value"]), d("16000"));

    let expenses = fx.a.get("/reports/expenses", &fx.mgr).await;
    assert_eq!(dec(&expenses.body["totals"]["amount"]), d("500"));
    let payments = fx.a.get("/reports/payments", &fx.mgr).await;
    assert_eq!(payments.body["rows"][0]["method"], "CASH");
    assert_eq!(
        fx.a.get("/reports/sales", &fx.mkt).await.status,
        StatusCode::FORBIDDEN
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn debts_are_aged_and_visible_to_every_manager(pool: PgPool) {
    let fx = setup(pool).await;
    let r = fx.a.get("/reports/debts", &fx.mgr).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["rows"][0]["open_invoices"], 2);
    assert_eq!(dec(&r.body["rows"][0]["days_0_30"]), d("8000"));
    assert_eq!(r.body["rows"][0]["days_90_plus"], Value::Null);
    assert_eq!(dec(&r.body["totals"]["total"]), d("8000"));
}

#[sqlx::test(migrations = "../migrations")]
async fn reports_export_to_xlsx_and_pdf(pool: PgPool) {
    let fx = setup(pool).await;
    let (status, ctype, body) = fx.a.raw("/reports/profit?format=xlsx", &fx.admin).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ctype,
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    assert!(body.starts_with(b"PK"), "xlsx is a zip container");
    let (status, ctype, pdf) = fx.a.raw("/reports/profit?format=pdf", &fx.admin).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ctype, "application/pdf");
    assert!(pdf.starts_with(b"%PDF"));
    let (_, _, debts) = fx.a.raw("/reports/debts?format=pdf&lang=rw", &fx.mgr).await;
    assert!(debts.starts_with(b"%PDF"));
    let (_, _, empty) =
        fx.a.raw(
            "/reports/sales?format=pdf&from=2026-01-01&to=2026-01-31",
            &fx.admin,
        )
        .await;
    assert!(empty.starts_with(b"%PDF"));
    if let Ok(dir) = std::env::var("PDF_SAMPLE_DIR") {
        std::fs::write(format!("{dir}/report-profit.pdf"), &pdf).unwrap();
        std::fs::write(format!("{dir}/report-profit.xlsx"), &body).unwrap();
        std::fs::write(format!("{dir}/report-debts-rw.pdf"), &debts).unwrap();
        std::fs::write(format!("{dir}/report-empty.pdf"), &empty).unwrap();
    }
    assert_eq!(
        fx.a.get("/reports/sales?format=csv", &fx.admin).await.body["error"]["code"],
        "invalid_format"
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn every_report_groups_by_day_with_the_same_totals(pool: PgPool) {
    let fx = setup(pool).await;
    for (kind, total) in [
        ("sales", Some("net")),
        ("profit", Some("net_profit")),
        ("expenses", Some("amount")),
        ("payments", Some("amount")),
        ("debts", Some("total")),
        ("purchases", Some("cost")),
        ("proformas", Some("amount")),
        ("marketing", Some("revenue")),
        ("business", Some("net_profit")),
        ("stock", None),
    ] {
        let default = fx.a.get(&format!("/reports/{kind}"), &fx.admin).await;
        let by_day =
            fx.a.get(&format!("/reports/{kind}?group_by=day"), &fx.admin)
                .await;
        assert_eq!(by_day.status, StatusCode::OK, "{kind}: {:?}", by_day.body);
        assert_eq!(by_day.body["columns"][0]["key"], "day", "{kind}");
        assert_eq!(
            by_day.body["rows"][0]["day"]
                .as_str()
                .unwrap_or_else(|| panic!("{kind} has no rows"))
                .len(),
            10
        );
        if let Some(key) = total {
            assert_eq!(
                dec(&by_day.body["totals"][key]),
                dec(&default.body["totals"][key]),
                "{kind}"
            );
        }
    }
    let due = fx.a.get("/reports/debts?group_by=day", &fx.mgr).await;
    assert_eq!(
        due.body["rows"][0]["day"],
        json!(kigali_today() + chrono::Duration::days(10))
    );
    // Two sales of 2 and 1 left the branches; transfers only count for one store.
    let all = fx.a.get("/reports/stock?group_by=day", &fx.admin).await;
    assert_eq!(dec(&all.body["rows"][0]["qty_out"]), d("3"));
    let own = fx.a.get("/reports/stock?group_by=day", &fx.mgr).await;
    assert_eq!(dec(&own.body["rows"][0]["qty_out"]), d("2"));
    assert!(dec(&own.body["rows"][0]["qty_in"]) > d("0"));
}

#[sqlx::test(migrations = "../migrations")]
async fn reversed_sales_and_voided_expenses_leave_profit(pool: PgPool) {
    let fx = setup(pool).await;
    // The payment settled the older branch invoice, so the second branch's can be reversed.
    let other_sales =
        fx.a.get(&format!("/sales?store_id={}", fx.other), &fx.admin)
            .await;
    let sale = id(&other_sales.body["items"][0]);
    let res =
        fx.a.post(
            &format!("/sales/{sale}/reverse"),
            &fx.admin,
            json!({ "reason": "Returned" }),
        )
        .await;
    assert_eq!(res.body["status"], "REVERSED", "{:?}", res.body);
    let expense = fx.a.get("/expenses", &fx.admin).await.body["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let res =
        fx.a.post(
            &format!("/expenses/{expense}/void"),
            &fx.admin,
            json!({ "reason": "Duplicate" }),
        )
        .await;
    assert_eq!(res.body["status"], "VOIDED", "{:?}", res.body);

    let r = fx.a.get("/reports/profit", &fx.admin).await;
    let t = &r.body["totals"];
    assert_eq!(dec(&t["revenue"]), d("6000"), "{:?}", r.body);
    assert_eq!(dec(&t["cost"]), d("4000"));
    assert_eq!(dec(&t["expenses"]), d("0"));
    assert_eq!(dec(&t["net_profit"]), d("2000"));
    assert_eq!(
        dec(&fx.a.get("/reports/sales", &fx.admin).await.body["totals"]["net"]),
        d("6000")
    );
    let dash = fx.a.get("/dashboard", &fx.admin).await.body;
    assert_eq!(dec(&dash["sales_today"]), d("6000"));
    assert_eq!(dec(&dash["net_profit_month"]), d("2000"));
}

#[sqlx::test(migrations = "../migrations")]
async fn dashboard_is_scoped_by_role(pool: PgPool) {
    let fx = setup(pool).await;
    let admin = fx.a.get("/dashboard", &fx.admin).await.body;
    assert_eq!(admin["role"], "ADMIN");
    assert_eq!(dec(&admin["sales_today"]), d("9000"));
    assert_eq!(admin["invoices_today"], 2);
    assert_eq!(dec(&admin["net_profit_month"]), d("2500"));
    assert_eq!(dec(&admin["customer_debt"]), d("8000"));
    assert_eq!(admin["low_stock_products"], 0);

    let mgr = fx.a.get("/dashboard", &fx.mgr).await.body;
    assert_eq!(dec(&mgr["sales_today"]), d("6000"));
    assert_eq!(dec(&mgr["expenses_month"]), d("500"));
    assert_eq!(dec(&mgr["payments_month"]), d("1000"));
    assert!(mgr.get("gross_profit_month").is_none());
    assert_eq!(mgr["low_stock_products"], 1);

    let mkt = fx.a.get("/dashboard", &fx.mkt).await.body;
    assert_eq!(mkt["proformas_month"], 1);
    assert_eq!(mkt["proformas_open"], 1);
    assert!(mkt.get("sales_today").is_none());
}

#[sqlx::test(migrations = "../migrations")]
async fn purchase_proforma_marketing_and_store_reports_for_admin_only(pool: PgPool) {
    let fx = setup(pool).await;
    // Convert the fixture's proforma (1 unit, issued by the marketer) through a sale.
    let list = fx.a.get("/proformas", &fx.admin).await;
    let pf =
        fx.a.get(
            &format!("/proformas/{}", id(&list.body["items"][0])),
            &fx.admin,
        )
        .await;
    let line = pf.body["lines"][0]["id"].clone();
    let s = fx
        .a
        .post(
            "/sales",
            &fx.admin,
            json!({ "customer_id": pf.body["customer_id"], "store_id": fx.other,
                    "items": [{ "product_id": pf.body["lines"][0]["product_id"], "qty": "1", "proforma_item_id": line }] }),
        )
        .await;
    assert_eq!(s.status, StatusCode::CREATED, "{:?}", s.body);
    let posted = post_on_credit(&fx.a, &fx.admin, &id(&s.body), None).await;
    assert_eq!(posted.status, StatusCode::OK, "{:?}", posted.body);

    for path in [
        "/reports/purchases",
        "/reports/proformas",
        "/reports/marketing",
        "/reports/business",
    ] {
        assert_eq!(
            fx.a.get(path, &fx.mgr).await.status,
            StatusCode::FORBIDDEN,
            "{path}"
        );
        assert_eq!(
            fx.a.get(path, &fx.mkt).await.status,
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }

    let r = fx.a.get("/reports/purchases", &fx.admin).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["rows"][0]["supplier"], "Supply Co");
    assert_eq!(r.body["totals"]["purchases"], 2);
    assert_eq!(dec(&r.body["totals"]["cost"]), d("22000"));

    let r =
        fx.a.get("/reports/proformas?group_by=status", &fx.admin)
            .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["rows"][0]["status"], "Converted");
    assert_eq!(r.body["rows"][0]["proformas"], 1);
    assert_eq!(dec(&r.body["totals"]["amount"]), d("3000"));

    let r = fx.a.get("/reports/marketing", &fx.admin).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let row = &r.body["rows"][0];
    assert_eq!(
        (
            &row["issued"],
            &row["any_converted"],
            &row["fully_converted"]
        ),
        (&json!(1), &json!(1), &json!(1))
    );
    assert_eq!(dec(&row["conversion_pct"]), d("100"));
    assert_eq!(dec(&row["revenue"]), d("3000"));

    let r = fx.a.get("/reports/business", &fx.admin).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["rows"].as_array().unwrap().len(), 3);
    let t = &r.body["totals"];
    assert_eq!(t["invoices"], 3);
    let profit = fx.a.get("/reports/profit", &fx.admin).await.body["totals"].clone();
    assert_eq!(dec(&t["net_sales"]), d("12000"));
    assert_eq!(dec(&t["cost"]), dec(&profit["cost"]));
    assert_eq!(dec(&t["expenses"]), d("500"));
    assert_eq!(dec(&t["net_profit"]), dec(&profit["net_profit"]));
    assert_eq!(dec(&t["cash"]), d("1000"));
    assert_eq!(dec(&t["bank"]), d("0"));
    assert_eq!(dec(&t["owed"]), d("11000"));
    // Goods bought were either sold or are still in stock.
    assert_eq!(dec(&t["cost"]) + dec(&t["stock_value"]), d("22000"));

    let one =
        fx.a.get(
            &format!("/reports/business?store_id={}", fx.branch),
            &fx.admin,
        )
        .await;
    assert_eq!(one.body["rows"].as_array().unwrap().len(), 1);
    let days = fx.a.get("/reports/business?group_by=day", &fx.admin).await;
    assert_eq!(days.status, StatusCode::OK, "{:?}", days.body);
    let t = &days.body["totals"];
    assert_eq!(dec(&t["net_sales"]), d("12000"));
    assert_eq!(dec(&t["purchases"]), d("22000"));
    assert!(t.get("stock_value").is_none());
    for query in ["format=pdf", "format=pdf&lang=rw", "format=xlsx"] {
        let x =
            fx.a.raw(&format!("/reports/business?{query}"), &fx.admin)
                .await;
        assert_eq!(x.0, StatusCode::OK, "{query}");
        if let Ok(dir) = std::env::var("PDF_SAMPLE_DIR") {
            let name = query.replace(['=', '&'], "-");
            std::fs::write(format!("{dir}/business-{name}"), &x.2).unwrap();
        }
    }

    let x =
        fx.a.raw("/reports/marketing?format=pdf&lang=rw", &fx.admin)
            .await;
    assert_eq!(x.0, StatusCode::OK);
    assert!(x.2.starts_with(b"%PDF"));
}

#[sqlx::test(migrations = "../migrations")]
async fn audit_log_is_listed_for_admin_only(pool: PgPool) {
    let fx = setup(pool).await;
    assert_eq!(
        fx.a.get("/audit", &fx.mgr).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        fx.a.get("/audit/tables", &fx.mkt).await.status,
        StatusCode::FORBIDDEN
    );

    let tables = fx.a.get("/audit/tables", &fx.admin).await;
    assert_eq!(tables.status, StatusCode::OK, "{:?}", tables.body);
    assert!(
        tables
            .body
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t == "stores")
    );

    let all = fx.a.get("/audit?per_page=5", &fx.admin).await;
    assert_eq!(all.status, StatusCode::OK, "{:?}", all.body);
    assert_eq!(all.body["items"].as_array().unwrap().len(), 5);
    assert!(all.body["total"].as_i64().unwrap() > 5);
    let ids: Vec<i64> = all.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_i64().unwrap())
        .collect();
    assert!(ids.windows(2).all(|w| w[0] > w[1]), "newest first");
    assert!(
        all.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["table_name"] != "auth_sessions"),
        "sessions are hidden unless asked for"
    );
    let sessions = fx.a.get("/audit?table=auth_sessions", &fx.admin).await;
    assert!(sessions.body["total"].as_i64().unwrap() > 0);
    assert!(
        sessions.body["items"][0]["new_values"]
            .get("refresh_token_hash")
            .is_none(),
        "token hashes are not stored"
    );

    let stores =
        fx.a.get(
            &format!("/audit?table=stores&row_id={}", fx.branch),
            &fx.admin,
        )
        .await;
    let items = stores.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{:?}", stores.body);
    assert_eq!(items[0]["action"], "INSERT");
    assert_eq!(items[0]["new_values"]["name"], "Musanze");
    assert_eq!(items[0]["actor_name"], "First Admin");

    let res = fx.a.get("/audit?action=DROP", &fx.admin).await;
    assert_eq!(res.body["error"]["code"], "invalid_action");
}
