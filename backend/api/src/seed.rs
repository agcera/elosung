//! Database seeds. `prod`: company settings, the main store and the first admin. `dev`: prod plus
//! connected sample data, created through the API so every rule, trigger and audit entry applies.

use std::{path::Path, sync::Arc};

use anyhow::{Context, Result, bail, ensure};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use chrono::{Duration, Local, NaiveDate, Utc};
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

use crate::{AppState, Limits, db, debts, email::Mailer, routes, site, users};

/// Company data for the prod seed, from `backend/seeds/company.json`.
#[derive(Deserialize)]
pub struct Company {
    pub settings: site::Settings,
    pub main_store: MainStore,
}

#[derive(Deserialize)]
pub struct MainStore {
    pub code: String,
    pub name: String,
    pub location: String,
    pub phone: Option<String>,
}

pub struct Admin {
    pub email: String,
    pub full_name: String,
}

pub fn load_company(path: &Path) -> Result<Company> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read company seed file {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} is not valid", path.display()))
}

fn ctx(name: &str) -> db::RequestContext {
    db::RequestContext {
        request_id: format!("seed-{name}-{}", Uuid::now_v7()),
        ..Default::default()
    }
}

/// Sets the company settings, creates the main store and the first admin when missing. Returns
/// the admin's activation link when an admin was created.
pub async fn prod(state: &AppState, company: &Company, admin: &Admin) -> Result<Option<String>> {
    site::save_settings(state, &ctx("settings"), None, &company.settings)
        .await
        .map_err(|e| anyhow::anyhow!("company settings: {e}"))?;

    let mut tx = db::begin(&state.db, &ctx("store")).await?;
    let has_main: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM stores WHERE store_type = 'MAIN')")
            .fetch_one(&mut *tx)
            .await?;
    if !has_main {
        let s = &company.main_store;
        sqlx::query(
            "INSERT INTO stores (code, name, location, phone, store_type) VALUES ($1, $2, $3, $4, 'MAIN')",
        )
        .bind(s.code.trim())
        .bind(s.name.trim())
        .bind(s.location.trim())
        .bind(s.phone.as_deref().map(str::trim).filter(|p| !p.is_empty()))
        .execute(&mut *tx)
        .await
        .context("main store")?;
    }
    tx.commit().await?;

    let has_admin: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE role = 'ADMIN')")
            .fetch_one(&state.db)
            .await?;
    if has_admin {
        return Ok(None);
    }
    users::bootstrap_admin(state, &admin.email, &admin.full_name)
        .await
        .map(Some)
}

/// Drops every table, view, function and type in the public schema, keeping the schema, its
/// grants and default privileges, so migrations rebuild an empty database. Development only.
pub async fn reset(owner: &sqlx::PgPool, cookie_secure: bool) -> Result<()> {
    ensure!(
        !cookie_secure,
        "reset is for development databases only (COOKIE_SECURE is true)"
    );
    sqlx::raw_sql(
        r#"DO $$
DECLARE r record;
BEGIN
  FOR r IN SELECT c.relname FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
           WHERE n.nspname = 'public' AND c.relkind IN ('v', 'm')
             AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = c.oid AND d.deptype = 'e') LOOP
    EXECUTE format('DROP VIEW IF EXISTS public.%I CASCADE', r.relname);
  END LOOP;
  FOR r IN SELECT c.relname FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
           WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p')
             AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = c.oid AND d.deptype = 'e') LOOP
    EXECUTE format('DROP TABLE IF EXISTS public.%I CASCADE', r.relname);
  END LOOP;
  FOR r IN SELECT p.oid::regprocedure AS sig FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
           WHERE n.nspname = 'public'
             AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = p.oid AND d.deptype = 'e') LOOP
    EXECUTE format('DROP FUNCTION IF EXISTS %s CASCADE', r.sig);
  END LOOP;
  FOR r IN SELECT t.typname FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
           WHERE n.nspname = 'public' AND t.typtype IN ('e', 'd', 'c') AND t.typrelid = 0
             AND NOT EXISTS (SELECT 1 FROM pg_depend d WHERE d.objid = t.oid AND d.deptype = 'e') LOOP
    EXECUTE format('DROP TYPE IF EXISTS public.%I CASCADE', r.typname);
  END LOOP;
END $$"#,
    )
    .execute(owner)
    .await
    .context("dropping database objects")?;
    Ok(())
}

/// In-process API client: requests go through the real router, emails stay in memory.
struct Api {
    router: Router,
    outbox: Arc<std::sync::Mutex<Vec<crate::email::OutgoingEmail>>>,
}

impl Api {
    fn new(state: &AppState) -> Self {
        let (mailer, outbox) = Mailer::memory();
        let state = AppState {
            mailer,
            limits: Arc::new(Limits::default()),
            ..state.clone()
        };
        Self {
            router: routes::router(state),
            outbox,
        }
    }

    async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
        extra: &[(&str, &str)],
    ) -> Result<(StatusCode, Value)> {
        let mut req = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"));
        if let Some(t) = token {
            req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        for (k, v) in extra {
            req = req.header(*k, *v);
        }
        let req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }?;
        let res = self.router.clone().oneshot(req).await?;
        let status = res.status();
        let bytes = res.into_body().collect().await?.to_bytes();
        Ok((
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        ))
    }

    /// POST that must succeed; returns the response body.
    async fn post(&self, path: &str, token: &str, body: Value) -> Result<Value> {
        self.send("POST", path, Some(token), body, &[]).await
    }

    async fn send(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Value,
        extra: &[(&str, &str)],
    ) -> Result<Value> {
        let (status, res) = self.call(method, path, token, Some(body), extra).await?;
        ensure!(status.is_success(), "{method} {path}: {status} {res}");
        Ok(res)
    }

    async fn id(&self, path: &str, token: &str, body: Value) -> Result<String> {
        let res = self.post(path, token, body).await?;
        res["id"]
            .as_str()
            .map(str::to_string)
            .with_context(|| format!("POST {path}: no id in {res}"))
    }

    /// Records a payment by `method`; whatever the customer still owes is due in `due_days`.
    async fn pay(
        &self,
        token: &str,
        key: &str,
        customer: &str,
        part: Value,
        due_days: i64,
    ) -> Result<Value> {
        let (_, statement) = self
            .call(
                "GET",
                &format!("/customers/{customer}/statement"),
                Some(token),
                None,
                &[],
            )
            .await?;
        let remaining = decimal(&statement["debt"])? - decimal(&part["amount"])?;
        let installments = if remaining.is_zero() {
            json!([])
        } else {
            json!([{ "due_date": due_in(due_days), "amount": remaining }])
        };
        self.send(
            "POST",
            "/payments",
            Some(token),
            json!({ "customer_id": customer, "parts": [part], "installments": installments }),
            &[("idempotency-key", key)],
        )
        .await
    }

    async fn activate(&self, link: &str, password: &str) -> Result<()> {
        let token = link
            .split("token=")
            .nth(1)
            .and_then(|t| t.split_whitespace().next())
            .context("activation link without token")?;
        self.send(
            "POST",
            "/auth/activate",
            None,
            json!({ "token": token, "password": password }),
            &[],
        )
        .await
        .map(|_| ())
    }

    async fn login(&self, identifier: &str, password: &str) -> Result<String> {
        let res = self
            .send(
                "POST",
                "/auth/login",
                None,
                json!({ "identifier": identifier, "password": password, "client": "mobile" }),
                &[],
            )
            .await?;
        res["access_token"]
            .as_str()
            .map(str::to_string)
            .context("login returned no token")
    }

    /// The activation link most recently mailed to `to`.
    async fn mailed_link(&self, to: &str) -> Result<String> {
        for _ in 0..100 {
            let found = self
                .outbox
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .rev()
                .find(|e| e.to == to)
                .map(|e| e.text.clone());
            if let Some(text) = found {
                return Ok(text);
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        bail!("no activation email for {to}")
    }

    /// Staff or customer account activated with `password`; returns an access token.
    async fn activated(&self, email: &str, password: &str) -> Result<String> {
        let link = self.mailed_link(email).await?;
        self.activate(&link, password).await?;
        self.login(email, password).await
    }
}

fn decimal(v: &Value) -> Result<Decimal> {
    v.as_str()
        .with_context(|| format!("expected an amount, got {v}"))?
        .parse()
        .context("amount")
}

fn due_in(days: i64) -> NaiveDate {
    debts::kigali_date(Utc::now()) + Duration::days(days)
}

/// Key used below, name (en), name (rw), unit, price, min stock.
type ProductRow = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
/// Manager token, store, customer index, items (product key, qty), post it.
type SaleRow<'a> = (
    &'a String,
    &'a String,
    usize,
    Vec<(&'static str, &'static str)>,
    bool,
);

/// What the dev seed created, for the summary it prints.
#[derive(Debug)]
pub struct DevSummary {
    pub accounts: Vec<(String, String)>,
    pub password: String,
}

/// Runs `prod`, then adds connected sample data. Refuses on a production-like configuration or a
/// database that already has products.
pub async fn dev(
    state: &AppState,
    company: &Company,
    admin: &Admin,
    password: &str,
) -> Result<DevSummary> {
    ensure!(
        !state.config.cookie_secure,
        "the dev seed is for development databases only (COOKIE_SECURE is true)"
    );
    let has_products: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM products)")
        .fetch_one(&state.db)
        .await?;
    ensure!(
        !has_products,
        "this database already has products; the dev seed runs once on an empty database"
    );

    let link = prod(state, company, admin).await?;
    let api = Api::new(state);
    let admin_token = match link {
        Some(link) => {
            api.activate(&link, password).await?;
            api.login(&admin.email, password).await?
        }
        None => api.login(&admin.email, password).await.context(
            "an admin already exists; set SEED_DEV_PASSWORD to that admin's password, or seed an empty database",
        )?,
    };
    let t = admin_token.as_str();
    let mut accounts = vec![("Admin".to_string(), admin.email.clone())];

    let main = api.call("GET", "/stores", Some(t), None, &[]).await?.1;
    let main = main
        .as_array()
        .and_then(|s| s.iter().find(|s| s["store_type"] == "MAIN"))
        .and_then(|s| s["id"].as_str())
        .context("main store missing")?
        .to_string();
    let musanze = api
        .id(
            "/stores",
            t,
            json!({ "code": "MUS", "name": "Musanze", "location": "Musanze, Northern Province",
                    "phone": "+250 788 100 200", "store_type": "BRANCH" }),
        )
        .await?;
    let huye = api
        .id(
            "/stores",
            t,
            json!({ "code": "HUY", "name": "Huye", "location": "Huye, Southern Province",
                    "phone": "+250 788 100 300", "store_type": "BRANCH" }),
        )
        .await?;

    let remera = api
        .id(
            "/stores",
            t,
            json!({ "code": "REM", "name": "Kigali Remera", "location": "Remera, Kigali",
                    "phone": "+250 788 100 400", "store_type": "BRANCH" }),
        )
        .await?;

    // Catalogue: (category en, rw, products).
    let catalogue: &[(&str, &str, &[ProductRow])] = &[
        (
            "Electrical",
            "Amashanyarazi",
            &[
                (
                    "EL-SOCK",
                    "Double socket",
                    "Soketi ebyiri",
                    "pc",
                    "3500",
                    "10",
                ),
                (
                    "EL-SWITCH",
                    "Light switch",
                    "Akabuto k'itara",
                    "pc",
                    "2500",
                    "10",
                ),
                (
                    "EL-CABLE25",
                    "Cable 2.5 mm²",
                    "Umugozi 2.5 mm²",
                    "m",
                    "900",
                    "100",
                ),
                (
                    "EL-BULB9",
                    "LED bulb 9 W",
                    "Itara LED 9 W",
                    "pc",
                    "2000",
                    "20",
                ),
            ],
        ),
        (
            "Plumbing",
            "Amazi",
            &[
                (
                    "PL-PIPE20",
                    "PVC pipe 20 mm",
                    "Umuyoboro PVC 20 mm",
                    "m",
                    "1200",
                    "50",
                ),
                (
                    "PL-TAP",
                    "Kitchen tap",
                    "Robine y'igikoni",
                    "pc",
                    "18000",
                    "3",
                ),
                (
                    "PL-ELBOW",
                    "Elbow 20 mm",
                    "Inkokora 20 mm",
                    "pc",
                    "400",
                    "30",
                ),
            ],
        ),
        (
            "Building",
            "Ubwubatsi",
            &[
                (
                    "BD-CEMENT",
                    "Cement 50 kg",
                    "Sima 50 kg",
                    "bag",
                    "14500",
                    "20",
                ),
                (
                    "BD-NAILS",
                    "Nails 3 inch",
                    "Imisumari santimetero 7.5",
                    "kg",
                    "2800",
                    "15",
                ),
                (
                    "BD-PAINT",
                    "Wall paint 20 L",
                    "Irangi ry'urukuta 20 L",
                    "pc",
                    "65000",
                    "2",
                ),
            ],
        ),
    ];
    let mut products: Vec<(String, String)> = Vec::new();
    for (cat_en, cat_rw, items) in catalogue {
        let category = api
            .id(
                "/categories",
                t,
                json!({ "name_en": cat_en, "name_rw": cat_rw }),
            )
            .await?;
        for (key, en, rw, unit, price, min) in *items {
            let id = api
                .id(
                    "/products",
                    t,
                    json!({ "category_id": category, "name_en": en, "name_rw": rw,
                            "unit": unit, "price": price, "min_stock": min }),
                )
                .await?;
            products.push((key.to_string(), id));
        }
    }
    let p = |key: &str| {
        products
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, id)| id.clone())
            .unwrap_or_default()
    };

    let suppliers = [
        ("Kigali Hardware Ltd", "Jean Bosco", "+250 788 200 100"),
        ("Great Lakes Electrical", "Aline M.", "+250 788 200 200"),
        ("Rwanda Building Supplies", "Eric N.", "+250 788 200 300"),
    ];
    let mut supplier_ids = Vec::new();
    for (name, contact, phone) in suppliers {
        supplier_ids.push(
            api.id(
                "/suppliers",
                t,
                json!({ "company_name": name, "contact_person": contact, "phone": phone }),
            )
            .await?,
        );
    }

    let today = Local::now().date_naive();
    let day = |n: i64| (today - Duration::days(n)).to_string();
    let purchases = [
        (
            0,
            20,
            vec![
                ("EL-SOCK", "120", "2400"),
                ("EL-SWITCH", "150", "1600"),
                ("EL-CABLE25", "1000", "600"),
                ("EL-BULB9", "200", "1300"),
            ],
        ),
        (
            2,
            14,
            vec![
                ("BD-CEMENT", "300", "11800"),
                ("BD-NAILS", "100", "2000"),
                ("BD-PAINT", "20", "52000"),
            ],
        ),
        (
            1,
            7,
            vec![
                ("PL-PIPE20", "600", "800"),
                ("PL-TAP", "15", "13500"),
                ("PL-ELBOW", "400", "250"),
                ("EL-SOCK", "60", "2350"),
            ],
        ),
    ];
    let mut first_purchase = String::new();
    for (i, (supplier, days_ago, items)) in purchases.iter().enumerate() {
        let items: Vec<Value> = items
            .iter()
            .map(|(key, qty, cost)| json!({ "product_id": p(key), "qty": qty, "unit_cost": cost }))
            .collect();
        let id = api
            .id(
                "/purchases",
                t,
                json!({ "supplier_id": supplier_ids[*supplier],
                        "purchase_date": day(*days_ago), "items": items }),
            )
            .await?;
        if i == 0 {
            first_purchase = id;
        }
    }

    for (to, items) in [
        (
            &musanze,
            vec![
                ("EL-SOCK", "40"),
                ("EL-SWITCH", "40"),
                ("EL-CABLE25", "300"),
                ("BD-CEMENT", "80"),
                ("PL-PIPE20", "150"),
            ],
        ),
        (
            &huye,
            vec![
                ("EL-BULB9", "60"),
                ("BD-CEMENT", "60"),
                ("BD-NAILS", "30"),
                ("PL-TAP", "4"),
                ("PL-ELBOW", "100"),
            ],
        ),
        (
            &remera,
            vec![
                ("BD-CEMENT", "80"),
                ("BD-NAILS", "30"),
                ("BD-PAINT", "6"),
                ("EL-CABLE25", "300"),
                ("EL-SOCK", "40"),
                ("EL-SWITCH", "40"),
            ],
        ),
    ] {
        let items: Vec<Value> = items
            .iter()
            .map(|(key, qty)| json!({ "product_id": p(key), "qty": qty }))
            .collect();
        api.post(
            "/transfers",
            t,
            json!({ "from_store_id": main, "to_store_id": to, "items": items, "notes": "Opening stock" }),
        )
        .await?;
    }

    // Staff, one per role (and a manager per branch).
    let staff = [
        (
            "STORE_MANAGER",
            "Grace Uwimana",
            "manager.remera@example.test",
            Some(&remera),
        ),
        (
            "STORE_MANAGER",
            "Patrick Habimana",
            "manager.musanze@example.test",
            Some(&musanze),
        ),
        (
            "STORE_MANAGER",
            "Diane Mukamana",
            "manager.huye@example.test",
            Some(&huye),
        ),
        (
            "MARKETER",
            "Olivier Niyonzima",
            "marketer@example.test",
            None,
        ),
    ];
    let mut tokens = Vec::new();
    for (role, name, email, store) in staff {
        api.post(
            "/users",
            t,
            json!({ "role": role, "full_name": name, "email": email, "store_id": store }),
        )
        .await?;
        tokens.push(api.activated(email, password).await?);
        accounts.push((format!("{name} ({role})"), email.to_string()));
    }
    let (mgr_remera, mgr_mus, mgr_huye, marketer) =
        (&tokens[0], &tokens[1], &tokens[2], &tokens[3]);

    let customers = [
        (
            "Alice Uwase",
            Some("Uwase Builders"),
            "+250 788 111 222",
            Some("alice@example.test"),
        ),
        (
            "Claude Mugisha",
            Some("Mugisha Electric"),
            "+250 788 333 444",
            None,
        ),
        ("Josiane Ingabire", None, "+250 788 555 666", None),
        (
            "Samuel Kayitare",
            Some("Kayitare Construction"),
            "+250 788 777 888",
            None,
        ),
        ("Beatrice Nyirahabimana", None, "+250 788 999 000", None),
    ];
    let mut customer_ids = Vec::new();
    for (name, company, phone, email) in customers {
        customer_ids.push(
            api.id(
                "/customers",
                mgr_remera,
                json!({ "full_name": name, "company_name": company, "phone": phone, "email": email }),
            )
            .await?,
        );
    }
    api.post(
        &format!("/customers/{}/invite", customer_ids[0]),
        mgr_remera,
        json!({}),
    )
    .await?;
    api.activated("alice@example.test", password).await?;
    accounts.push((
        "Alice Uwase (customer portal)".into(),
        "alice@example.test".into(),
    ));

    let mut key = 0u32;
    let mut next_key = || {
        key += 1;
        format!("seed-{key:06}-{}", Uuid::now_v7())
    };
    // Sales: (manager token, store, customer index, items, post?).
    let sales: [SaleRow; 7] = [
        (
            mgr_remera,
            &remera,
            0,
            vec![("BD-CEMENT", "40"), ("BD-NAILS", "10")],
            true,
        ),
        (
            mgr_remera,
            &remera,
            1,
            vec![
                ("EL-CABLE25", "200"),
                ("EL-SOCK", "25"),
                ("EL-SWITCH", "25"),
            ],
            true,
        ),
        (
            mgr_mus,
            &musanze,
            3,
            vec![("BD-CEMENT", "30"), ("PL-PIPE20", "60")],
            true,
        ),
        (
            mgr_mus,
            &musanze,
            2,
            vec![("EL-SOCK", "4"), ("EL-SWITCH", "4")],
            true,
        ),
        (
            mgr_huye,
            &huye,
            4,
            vec![("EL-BULB9", "12"), ("PL-TAP", "1")],
            true,
        ),
        (mgr_huye, &huye, 0, vec![("BD-CEMENT", "10")], true),
        (mgr_remera, &remera, 2, vec![("BD-PAINT", "2")], false),
    ];
    let mut posted = Vec::new();
    for (tok, store, customer, items, post) in sales {
        let items: Vec<Value> = items
            .iter()
            .map(|(key, qty)| json!({ "product_id": p(key), "qty": qty }))
            .collect();
        let draft = api
            .post(
                "/sales",
                tok,
                json!({ "customer_id": customer_ids[customer], "store_id": store, "items": items }),
            )
            .await?;
        let sale = draft["id"].as_str().context("sale id")?.to_string();
        if post {
            let k = next_key();
            api.send(
                "POST",
                &format!("/sales/{sale}/post"),
                Some(tok),
                json!({ "installments": [{ "due_date": due_in(14), "amount": draft["total"] }] }),
                &[("idempotency-key", &k)],
            )
            .await?;
            posted.push((tok, sale));
        } else {
            api.post(
                &format!("/sales/{sale}/discount-requests"),
                tok,
                json!({ "percent": "5", "reason": "Repeat customer" }),
            )
            .await?;
        }
    }
    // The last Huye sale was entered twice by mistake.
    api.post(
        &format!("/sales/{}/reverse", posted[5].1),
        t,
        json!({ "reason": "Entered twice" }),
    )
    .await?;

    // Payments: full, partial, and one bounced cheque reversed.
    for (tok, customer, amount, method, reference, due_days) in [
        (mgr_remera, 0, "300000", "BANK", Some("BK-88213"), 2),
        (mgr_remera, 1, "150000", "MOBILE_MONEY", Some("MM-55120"), 0),
        (mgr_mus, 3, "200000", "CASH", None, 21),
        (mgr_huye, 4, "42000", "CASH", None, 30),
    ] {
        let part = json!({ "method": method, "amount": amount, "external_ref": reference });
        api.pay(tok, &next_key(), &customer_ids[customer], part, due_days)
            .await?;
    }
    let part = json!({ "method": "CASH", "amount": "20000" });
    let bounced = api
        .pay(mgr_mus, &next_key(), &customer_ids[2], part, 14)
        .await?;
    let bounced = bounced["payments"][0]["id"]
        .as_str()
        .context("payment id")?;
    api.post(
        &format!("/payments/{bounced}/reverse"),
        t,
        json!({ "reason": "Counterfeit note found at banking" }),
    )
    .await?;

    for (customer, items) in [
        (0, vec![("BD-CEMENT", "100"), ("BD-PAINT", "4")]),
        (
            3,
            vec![("PL-PIPE20", "300"), ("PL-ELBOW", "120"), ("PL-TAP", "6")],
        ),
    ] {
        let items: Vec<Value> = items
            .iter()
            .map(|(key, qty)| json!({ "product_id": p(key), "qty": qty }))
            .collect();
        api.post(
            "/proformas",
            marketer,
            json!({ "customer_id": customer_ids[customer], "items": items }),
        )
        .await?;
    }

    let fuel = api
        .id(
            "/expense-categories",
            t,
            json!({ "name_en": "Fuel", "name_rw": "Lisansi" }),
        )
        .await?;
    let rent = api
        .id(
            "/expense-categories",
            t,
            json!({ "name_en": "Rent", "name_rw": "Ubukode" }),
        )
        .await?;
    for (tok, category, amount, description) in [
        (mgr_remera, &fuel, "25000", "Delivery to Gisozi site"),
        (mgr_remera, &rent, "450000", "Shop rent, this month"),
        (mgr_mus, &fuel, "18000", "Pickup from Kigali"),
        (mgr_huye, &rent, "250000", "Shop rent, this month"),
    ] {
        api.post(
            "/expenses",
            tok,
            json!({ "category_id": category, "amount": amount, "description": description }),
        )
        .await?;
    }

    for (name, phone, items, message) in [
        (
            "Eric Ndayisaba",
            "+250 788 121 314",
            vec![("BD-CEMENT", "50")],
            "Delivery to Kicukiro?",
        ),
        (
            "Marie Claire",
            "+250 788 151 617",
            vec![("EL-SOCK", "10"), ("EL-BULB9", "10")],
            "",
        ),
        (
            "Kevin Mutabazi",
            "+250 788 181 920",
            vec![("PL-TAP", "2")],
            "Do you install?",
        ),
    ] {
        let items: Vec<Value> = items
            .iter()
            .map(|(key, qty)| json!({ "product_id": p(key), "qty": qty }))
            .collect();
        api.send(
            "POST",
            "/public/quote-requests",
            None,
            json!({ "name": name, "phone": phone, "items": items,
                    "message": (!message.is_empty()).then_some(message) }),
            &[],
        )
        .await?;
    }

    api.post(
        "/stock/adjustments",
        t,
        json!({ "store_id": main, "batch_id": first_batch(&api, t, &first_purchase).await?,
                "qty_change": "-2", "reason": "Damaged in storage" }),
    )
    .await?;

    attach_pdf(&api, t, &first_purchase).await?;

    Ok(DevSummary {
        accounts,
        password: password.to_string(),
    })
}

async fn first_batch(api: &Api, token: &str, purchase: &str) -> Result<String> {
    let (_, res) = api
        .call(
            "GET",
            &format!("/purchases/{purchase}"),
            Some(token),
            None,
            &[],
        )
        .await?;
    res["items"][0]["id"]
        .as_str()
        .map(str::to_string)
        .context("purchase has no batch")
}

/// A small valid PDF attached to the purchase, so the attachments screen has a file to show.
async fn attach_pdf(api: &Api, token: &str, purchase: &str) -> Result<()> {
    let pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[]/Count 0>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";
    let req = Request::builder()
        .method("POST")
        .uri(format!(
            "/api/v1/purchases/{purchase}/attachments?file_name=supplier-invoice.pdf"
        ))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/pdf")
        .body(Body::from(pdf.to_vec()))?;
    let res = api.router.clone().oneshot(req).await?;
    ensure!(
        res.status().is_success(),
        "attachment upload: {}",
        res.status()
    );
    Ok(())
}
