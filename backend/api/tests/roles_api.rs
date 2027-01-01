//! Who may call what: every API route against every role and against no sign-in. Allowed roles
//! must get a success on reads; every other role must be refused (403, or 404 where a record is
//! hidden from them) before anything changes. A guard test fails when a route in `src/` has no row.

mod common;
mod fixture;

use std::collections::BTreeSet;

use axum::http::StatusCode;
use fixture::{Scenario, png_image, scenario};
use serde_json::{Value, json};
use sqlx::PgPool;

struct Case {
    method: &'static str,
    path: String,
    body: Option<Value>,
    /// Roles allowed: A admin, M store manager, K marketer, C customer. "*" is a public read,
    /// "-" a sign-in-free form route.
    allowed: &'static str,
}

fn c(
    method: &'static str,
    path: impl Into<String>,
    body: Option<Value>,
    allowed: &'static str,
) -> Case {
    Case {
        method,
        path: path.into(),
        body,
        allowed,
    }
}

fn cases(s: &Scenario) -> Vec<Case> {
    let none = || None;
    let reason = || Some(json!({ "reason": "Test" }));
    let customer = json!({ "full_name": "Bob", "phone": "0788999000" });
    let sale = json!({ "customer_id": s.customer, "store_id": s.branch, "items": [{ "product_id": s.product, "qty": "1" }] });
    vec![
        c("GET", "/auth/me", none(), "AMKC"),
        c(
            "PUT",
            "/auth/me/preferences",
            Some(json!({ "language": "en" })),
            "AMKC",
        ),
        c("GET", "/users", none(), "A"),
        c(
            "POST",
            "/users",
            Some(json!({ "full_name": "X", "role": "MARKETER", "email": "x@example.test" })),
            "A",
        ),
        c("GET", format!("/users/{}", s.mgr_user), none(), "A"),
        c(
            "PATCH",
            format!("/users/{}", s.mgr_user),
            Some(json!({ "full_name": "Y" })),
            "A",
        ),
        c(
            "POST",
            format!("/users/{}/resend-activation", s.mgr_user),
            Some(json!({})),
            "A",
        ),
        c(
            "POST",
            "/activity/ping",
            Some(json!({ "app_id": s.main, "platform": "web", "screen": "/dashboard" })),
            "AMKC",
        ),
        c(
            "POST",
            "/activity/errors",
            Some(json!({ "platform": "web", "screen": "/dashboard", "message": "x" })),
            "AMKC",
        ),
        c("GET", "/activity/now", none(), "A"),
        c("GET", "/activity/usage?by=days", none(), "A"),
        c("GET", "/activity/log", none(), "A"),
        c("GET", "/app-builds/latest", none(), "AMK"),
        c("GET", "/audit", none(), "A"),
        c("GET", "/audit/tables", none(), "A"),
        c("GET", "/stores", none(), "AMK"),
        c(
            "POST",
            "/stores",
            Some(json!({ "code": "BR9", "name": "X", "location": "X" })),
            "A",
        ),
        c(
            "PATCH",
            format!("/stores/{}", s.branch),
            Some(json!({ "name": "Y" })),
            "A",
        ),
        c("GET", "/categories", none(), "AMK"),
        c(
            "POST",
            "/categories",
            Some(json!({ "name_en": "X", "name_rw": "X" })),
            "A",
        ),
        c(
            "PATCH",
            format!("/categories/{}", s.category),
            Some(json!({ "name_en": "Y" })),
            "A",
        ),
        c("GET", "/products", none(), "AMK"),
        c(
            "POST",
            "/products",
            Some(
                json!({ "category_id": s.category, "name_en": "X", "name_rw": "X", "unit": "pc", "price": "1" }),
            ),
            "A",
        ),
        c("GET", format!("/products/{}", s.product), none(), "AMK"),
        c(
            "PATCH",
            format!("/products/{}", s.product),
            Some(json!({ "name_en": "Y" })),
            "A",
        ),
        c(
            "GET",
            format!("/products/{}/prices", s.product),
            none(),
            "AMK",
        ),
        c(
            "POST",
            format!("/products/{}/prices", s.product),
            Some(json!({ "price": "5000" })),
            "A",
        ),
        c("PUT", format!("/products/{}/image", s.product), none(), "A"),
        c(
            "DELETE",
            format!("/products/{}/image", s.product),
            none(),
            "A",
        ),
        c("GET", "/customers", none(), "AMK"),
        c("POST", "/customers", Some(customer.clone()), "AM"),
        c("GET", format!("/customers/{}", s.customer), none(), "AMK"),
        c(
            "PATCH",
            format!("/customers/{}", s.customer),
            Some(json!({ "phone": "0788999001" })),
            "AM",
        ),
        c(
            "POST",
            format!("/customers/{}/invite", s.customer),
            Some(json!({})),
            "AM",
        ),
        c("GET", "/me/customer", none(), "C"),
        c("GET", "/suppliers", none(), "A"),
        c(
            "POST",
            "/suppliers",
            Some(json!({ "company_name": "X" })),
            "A",
        ),
        c("GET", format!("/suppliers/{}", s.supplier), none(), "A"),
        c(
            "PATCH",
            format!("/suppliers/{}", s.supplier),
            Some(json!({ "company_name": "Y" })),
            "A",
        ),
        c("GET", "/purchases", none(), "A"),
        c(
            "POST",
            "/purchases",
            Some(
                json!({ "supplier_id": s.supplier, "purchase_date": "2026-12-01","items": [{ "product_id": s.product, "qty": "1", "unit_cost": "1" }] }),
            ),
            "A",
        ),
        c("GET", format!("/purchases/{}", s.purchase), none(), "A"),
        c(
            "POST",
            format!("/purchases/{}/reverse", s.purchase),
            reason(),
            "A",
        ),
        c(
            "GET",
            format!("/purchases/{}/labels", s.purchase),
            none(),
            "A",
        ),
        c("GET", "/transfers", none(), "AM"),
        c(
            "POST",
            "/transfers",
            Some(
                json!({ "from_store_id": s.main, "to_store_id": s.branch, "items": [{ "product_id": s.product, "qty": "1" }] }),
            ),
            "A",
        ),
        c("GET", format!("/transfers/{}", s.transfer), none(), "AM"),
        c(
            "POST",
            format!("/transfers/{}/reverse", s.transfer),
            reason(),
            "A",
        ),
        c("GET", "/stock", none(), "AM"),
        c("GET", "/stock/batches", none(), "AM"),
        c("GET", "/stock/movements", none(), "AM"),
        c(
            "POST",
            "/stock/adjustments",
            Some(
                json!({ "store_id": s.main, "batch_id": s.batch, "qty_change": "-1", "reason": "x" }),
            ),
            "A",
        ),
        c(
            "GET",
            format!("/stock/batches/{}/label", s.batch),
            none(),
            "AM",
        ),
        c("GET", "/proformas", none(), "AMK"),
        c(
            "POST",
            "/proformas",
            Some(
                json!({ "customer_id": s.customer, "items": [{ "product_id": s.product, "qty": "1" }] }),
            ),
            "AMK",
        ),
        c("GET", format!("/proformas/{}", s.proforma), none(), "AMK"),
        c(
            "POST",
            format!("/proformas/{}/cancel", s.proforma),
            Some(json!({})),
            "AK",
        ),
        c(
            "GET",
            format!("/proformas/{}/pdf", s.proforma),
            none(),
            "AMK",
        ),
        c("GET", "/sales", none(), "AM"),
        c("POST", "/sales", Some(sale.clone()), "AM"),
        c("GET", format!("/sales/{}", s.posted), none(), "AMC"),
        c(
            "PUT",
            format!("/sales/{}", s.draft),
            Some(sale.clone()),
            "AM",
        ),
        c("DELETE", format!("/sales/{}", s.draft), none(), "AM"),
        c(
            "POST",
            format!("/sales/{}/post", s.draft),
            Some(json!({})),
            "AM",
        ),
        c(
            "POST",
            format!("/sales/{}/reverse", s.posted),
            reason(),
            "A",
        ),
        c("GET", format!("/sales/{}/pdf", s.posted), none(), "AMC"),
        c(
            "POST",
            format!("/sales/{}/discount-requests", s.draft),
            Some(json!({ "percent": "5", "reason": "x" })),
            "AM",
        ),
        c("GET", "/discount-requests", none(), "AM"),
        c(
            "POST",
            format!("/discount-requests/{}/approve", s.discount),
            Some(json!({})),
            "A",
        ),
        c(
            "POST",
            format!("/discount-requests/{}/reject", s.discount),
            Some(json!({})),
            "A",
        ),
        c("GET", "/payments", none(), "AM"),
        c(
            "POST",
            "/payments",
            Some(common::payment(&s.customer, "CASH", "1", "6999")),
            "AM",
        ),
        c("GET", format!("/payments/{}", s.payment), none(), "AMC"),
        c(
            "POST",
            format!("/payments/{}/reverse", s.payment),
            reason(),
            "A",
        ),
        c(
            "GET",
            format!("/customers/{}/statement", s.customer),
            none(),
            "AM",
        ),
        c("GET", "/debts", none(), "AM"),
        c("GET", "/debts/due", none(), "AM"),
        c("GET", "/search", none(), "AMKC"),
        c("GET", "/me/statement", none(), "C"),
        c("GET", "/expense-categories", none(), "AM"),
        c(
            "POST",
            "/expense-categories",
            Some(json!({ "name_en": "X", "name_rw": "X" })),
            "A",
        ),
        c(
            "PATCH",
            format!("/expense-categories/{}", s.expense_category),
            Some(json!({ "name_en": "Y" })),
            "A",
        ),
        c("GET", "/expenses", none(), "AM"),
        c(
            "POST",
            "/expenses",
            Some(json!({ "category_id": s.expense_category, "amount": "1", "description": "x" })),
            "AM",
        ),
        c("GET", format!("/expenses/{}", s.expense), none(), "AM"),
        c(
            "POST",
            format!("/expenses/{}/void", s.expense),
            reason(),
            "A",
        ),
        c("GET", "/dashboard", none(), "AMKC"),
        c("GET", "/nav-counts", none(), "AMKC"),
        c("GET", "/reports/sales", none(), "AM"),
        c("GET", "/reports/expenses", none(), "AM"),
        c("GET", "/reports/payments", none(), "AM"),
        c("GET", "/reports/stock", none(), "AM"),
        c("GET", "/reports/debts", none(), "AM"),
        c("GET", "/reports/profit", none(), "A"),
        c("GET", "/reports/purchases", none(), "A"),
        c("GET", "/reports/proformas", none(), "A"),
        c("GET", "/reports/marketing", none(), "A"),
        c("GET", "/reports/business", none(), "A"),
        c("GET", "/settings", none(), "A"),
        c(
            "PUT",
            "/settings",
            Some(
                json!({ "proforma_validity_days": 7, "company_phone": "1", "company_email": "a@b.co",
                         "company_address": "x", "company_hours": "x", "tagline_en": "x", "tagline_rw": "x",
                         "about_en": "x", "about_rw": "x", "show_prices": false }),
            ),
            "A",
        ),
        c("GET", "/quote-requests", none(), "AK"),
        c(
            "GET",
            format!("/quote-requests/{}", s.quote_request),
            none(),
            "AK",
        ),
        c(
            "POST",
            format!("/quote-requests/{}/handled", s.quote_request),
            Some(json!({})),
            "AK",
        ),
        c(
            "GET",
            format!("/purchases/{}/attachments", s.purchase),
            none(),
            "A",
        ),
        c(
            "POST",
            format!("/purchases/{}/attachments", s.purchase),
            none(),
            "A",
        ),
        c(
            "GET",
            format!("/transfers/{}/attachments", s.transfer),
            none(),
            "AM",
        ),
        c(
            "POST",
            format!("/transfers/{}/attachments", s.transfer),
            none(),
            "AM",
        ),
        c(
            "GET",
            format!("/sales/{}/attachments", s.posted),
            none(),
            "AM",
        ),
        c(
            "POST",
            format!("/sales/{}/attachments", s.posted),
            none(),
            "AM",
        ),
        c(
            "GET",
            format!("/payments/{}/attachments", s.payment),
            none(),
            "AM",
        ),
        c(
            "POST",
            format!("/payments/{}/attachments", s.payment),
            none(),
            "AM",
        ),
        c(
            "GET",
            format!("/expenses/{}/attachments", s.expense),
            none(),
            "AM",
        ),
        c(
            "POST",
            format!("/expenses/{}/attachments", s.expense),
            none(),
            "AM",
        ),
        c("GET", format!("/attachments/{}", s.attachment), none(), "A"),
        c(
            "DELETE",
            format!("/attachments/{}", s.attachment),
            none(),
            "A",
        ),
        c("GET", "/public/site", none(), "*"),
        c("GET", "/public/products", none(), "*"),
        c(
            "GET",
            format!("/public/products/{}/image", s.product),
            none(),
            "*",
        ),
        c("POST", "/public/quote-requests", none(), "-"),
        c("POST", "/app-builds/expo", none(), "-"),
        c("POST", "/auth/login", none(), "-"),
        c("POST", "/auth/refresh", none(), "-"),
        c("POST", "/auth/logout", none(), "-"),
        c("POST", "/auth/activate", none(), "-"),
        c("POST", "/auth/link-account", none(), "-"),
        c("POST", "/auth/password-reset/request", none(), "-"),
        c("POST", "/auth/password-reset/confirm", none(), "-"),
    ]
}

async fn send(s: &Scenario, case: &Case, token: Option<&str>) -> StatusCode {
    if case.method == "PUT"
        && case.path.ends_with("/image")
        && let Some(t) = token
    {
        return s
            .a
            .send_bytes("PUT", &case.path, t, "image/png", png_image())
            .await
            .status;
    }
    s.a.call(
        case.method,
        &case.path,
        token,
        case.body.clone(),
        &[("idempotency-key", "role-matrix-key")],
    )
    .await
    .status
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn nav_counts_show_only_what_each_role_must_act_on(pool: PgPool) {
    let s = scenario(pool).await;
    let db = &s.a.state.db;
    let count = |sql: &'static str| async move {
        sqlx::query_scalar::<_, i64>(sql)
            .fetch_one(db)
            .await
            .unwrap()
    };
    let drafts = count("SELECT count(*) FROM sales WHERE status = 'DRAFT'").await;
    let pending = count("SELECT count(*) FROM discount_requests WHERE status = 'PENDING'").await;
    let quotes = count("SELECT count(*) FROM quote_requests WHERE status = 'NEW'").await;
    let expect = |n: i64| if n > 0 { json!(n) } else { Value::Null };

    let admin = s.a.get("/nav-counts", &s.admin).await;
    assert_eq!(admin.status, StatusCode::OK);
    assert_eq!(admin.body["sales"], expect(drafts));
    assert_eq!(admin.body["discounts"], expect(pending));
    assert_eq!(admin.body["quote-requests"], expect(quotes));
    assert!(
        admin
            .body
            .as_object()
            .unwrap()
            .values()
            .all(|v| v.as_i64().unwrap() > 0)
    );

    let mkt = s.a.get("/nav-counts", &s.mkt).await.body;
    let keys: Vec<_> = mkt.as_object().unwrap().keys().cloned().collect();
    assert!(keys.iter().all(|k| k == "quote-requests"), "{keys:?}");
    let mgr = s.a.get("/nav-counts", &s.mgr).await.body;
    assert!(mgr.get("discounts").is_none() && mgr.get("quote-requests").is_none());
    let cust = s.a.get("/nav-counts", &s.cust).await.body;
    assert!(cust.as_object().unwrap().keys().all(|k| k == "invoices"));
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn every_route_refuses_roles_that_may_not_use_it(pool: PgPool) {
    let s = scenario(pool).await;
    let roles = [
        ('A', &s.admin),
        ('M', &s.mgr),
        ('K', &s.mkt),
        ('C', &s.cust),
    ];
    let mut failures = Vec::new();
    for case in cases(&s) {
        let what = format!("{} {}", case.method, case.path);
        // Sign-in, public form and webhook routes need no account; auth_api, site_api and app_builds_api test them.
        if case.allowed == "-" {
            continue;
        }
        let anon = send(&s, &case, None).await;
        if case.allowed == "*" {
            if !anon.is_success() {
                failures.push(format!("{what}: public route gave {anon}"));
            }
            continue;
        }
        if anon != StatusCode::UNAUTHORIZED {
            failures.push(format!("{what}: no sign-in gave {anon}"));
        }
        for (role, token) in roles {
            let allowed = case.allowed.contains(role);
            if allowed && case.method != "GET" {
                continue;
            }
            let got = send(&s, &case, Some(token)).await;
            let ok = if allowed {
                got.is_success()
            } else {
                got == StatusCode::FORBIDDEN || got == StatusCode::NOT_FOUND
            };
            if !ok {
                let want = if allowed { "success" } else { "403/404" };
                failures.push(format!("{what}: role {role} gave {got}, expected {want}"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Every `.route(...)` path and method in `src/` must have a row above.
#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn every_route_has_a_row(pool: PgPool) {
    let s = scenario(pool).await;
    let ids = [
        &s.main,
        &s.branch,
        &s.category,
        &s.product,
        &s.supplier,
        &s.purchase,
        &s.batch,
        &s.transfer,
        &s.customer,
        &s.proforma,
        &s.draft,
        &s.posted,
        &s.discount,
        &s.payment,
        &s.expense_category,
        &s.expense,
        &s.quote_request,
        &s.mgr_user,
        &s.attachment,
    ];
    let covered: BTreeSet<String> = cases(&s)
        .iter()
        .map(|c| {
            let mut p = c.path.split('?').next().unwrap().to_string();
            for id in ids {
                p = p.replace(id.as_str(), "{}");
            }
            format!("{} {}", c.method, p)
        })
        .collect();

    let mut in_src = BTreeSet::new();
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let prefixes = [("auth/routes.rs", "/auth"), ("users.rs", "/users")];
    let route = regex_lite(r#"\.route\(\s*"([^"]+)",\s*([^)]*(?:\([^)]*\)[^)]*)*)"#);
    for entry in walk(src) {
        let rel = entry
            .strip_prefix(src)
            .unwrap()
            .trim_start_matches('/')
            .to_string();
        let text = std::fs::read_to_string(&entry).unwrap();
        let prefix = prefixes
            .iter()
            .find(|(f, _)| *f == rel)
            .map(|(_, p)| *p)
            .unwrap_or("");
        for (path, handlers) in route(&text) {
            if path == "/health" {
                continue;
            }
            let full = format!(
                "{prefix}{}",
                if path == "/" && !prefix.is_empty() {
                    ""
                } else {
                    &path
                }
            );
            let norm = brace_ids(&full);
            for (m, verb) in [
                ("get(", "GET"),
                ("post(", "POST"),
                ("put(", "PUT"),
                ("patch(", "PATCH"),
                ("delete(", "DELETE"),
            ] {
                if handlers.contains(m) {
                    in_src.insert(format!("{verb} {norm}"));
                }
            }
        }
    }
    let missing: Vec<_> = in_src.difference(&covered).collect();
    assert!(missing.is_empty(), "routes without a role row: {missing:?}");
}

fn brace_ids(path: &str) -> String {
    path.split('/')
        .map(|seg| if seg.starts_with('{') { "{}" } else { seg })
        .collect::<Vec<_>>()
        .join("/")
}

fn walk(dir: &str) -> Vec<String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(p.to_str().unwrap()));
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p.to_str().unwrap().to_string());
        }
    }
    out
}

/// Finds `.route("<path>", <method chain>)` calls; the chain runs to the call's closing paren.
fn regex_lite(_: &str) -> impl Fn(&str) -> Vec<(String, String)> {
    |text: &str| {
        let mut out = Vec::new();
        let mut rest = text;
        while let Some(i) = rest.find(".route(") {
            rest = &rest[i + ".route(".len()..];
            let Some(q1) = rest.find('"') else { break };
            let after = &rest[q1 + 1..];
            let Some(q2) = after.find('"') else { break };
            let path = after[..q2].to_string();
            let mut depth = 1;
            let mut end = 0;
            for (j, ch) in rest.char_indices() {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            end = j;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let chain = rest[q1 + 1 + q2 + 1..end].to_string();
            out.push((path, chain));
            rest = &rest[end..];
        }
        out
    }
}
