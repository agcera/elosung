//! Shared HTTP test harness: builds the router over a `sqlx::test` database with an
//! in-memory mailer and drives it without a network socket.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use elosung_api::{
    AppState, Limits,
    config::{Config, EmailConfig, SmtpConfig, SmtpTls},
    email::{Mailer, OutgoingEmail},
    routes,
    storage::{self, StorageConfig},
    users,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

pub struct App {
    pub router: Router,
    pub state: AppState,
    pub outbox: Arc<Mutex<Vec<OutgoingEmail>>>,
}

pub fn app(pool: PgPool) -> App {
    let (mailer, outbox) = Mailer::memory();
    let state = AppState {
        db: pool,
        config: Arc::new(Config {
            database_url: String::new(),
            migration_database_url: None,
            bind_addr: String::new(),
            run_migrations: false,
            app_base_url: "https://app.example.test".into(),
            cookie_secure: true,
            // Lets tests pick a client address with X-Forwarded-For; without the header nothing changes.
            trust_proxy: true,
            cors_origins: vec![],
            email: EmailConfig::Smtp(SmtpConfig {
                host: "unused".into(),
                port: 25,
                tls: SmtpTls::None,
                username: None,
                password: None,
            }),
            email_from: "no-reply@example.test".into(),
            email_from_name: "E,Losung Ltd".into(),
            storage: StorageConfig {
                endpoint: "memory".into(),
                bucket: "test".into(),
                access_key_id: "unused".into(),
                secret_access_key: "unused".into(),
                region: "auto".into(),
            },
            expo_webhook_secret: Some(EXPO_WEBHOOK_SECRET.into()),
        }),
        storage: storage::memory(),
        mailer,
        limits: Arc::new(Limits::default()),
    };
    App {
        router: routes::router(state.clone()),
        state,
        outbox,
    }
}

pub struct Res {
    pub status: StatusCode,
    pub body: Value,
    pub set_cookies: Vec<String>,
}

impl App {
    pub async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
        extra: &[(&str, &str)],
    ) -> Res {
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
        }
        .unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let set_cookies = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .collect();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Res {
            status,
            body,
            set_cookies,
        }
    }

    /// Sends a raw body (for image uploads).
    pub async fn send_bytes(
        &self,
        method: &str,
        path: &str,
        token: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Res {
        let req = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(bytes))
            .unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        Res {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            set_cookies: vec![],
        }
    }

    /// Runs a prebuilt request; returns status, content type and raw body.
    pub async fn raw_unauthenticated(&self, req: Request<Body>) -> (StatusCode, String, Vec<u8>) {
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let ctype = res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        (status, ctype, bytes)
    }

    /// GET returning status, content type and raw body (for PDFs).
    pub async fn raw(&self, path: &str, token: &str) -> (StatusCode, String, Vec<u8>) {
        let req = Request::builder()
            .uri(format!("/api/v1{path}"))
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let ctype = res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        (status, ctype, bytes)
    }

    pub async fn get(&self, path: &str, token: &str) -> Res {
        self.call("GET", path, Some(token), None, &[]).await
    }

    pub async fn post(&self, path: &str, token: &str, body: Value) -> Res {
        self.call("POST", path, Some(token), Some(body), &[]).await
    }

    pub async fn patch(&self, path: &str, token: &str, body: Value) -> Res {
        self.call("PATCH", path, Some(token), Some(body), &[]).await
    }

    pub async fn emails_to(&self, to: &str) -> Vec<OutgoingEmail> {
        // Delivery is spawned and may render a PDF first; wait up to 3 s for it to land in the outbox.
        for _ in 0..300 {
            let found: Vec<_> = self
                .outbox
                .lock()
                .unwrap()
                .iter()
                .filter(|e| e.to == to)
                .cloned()
                .collect();
            if !found.is_empty() {
                return found;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        vec![]
    }

    pub async fn login(&self, identifier: &str, password: &str) -> Res {
        self.call(
            "POST",
            "/auth/login",
            None,
            Some(json!({ "identifier": identifier, "password": password, "client": "mobile" })),
            &[],
        )
        .await
    }
}

pub fn token_from_link(text: &str) -> String {
    let start = text.find("token=").expect("link with token") + 6;
    text[start..].split_whitespace().next().unwrap().to_string()
}

pub const ADMIN_EMAIL: &str = "admin@example.test";
pub const ADMIN_PW: &str = "river-stone42-lamp";
pub const EXPO_WEBHOOK_SECRET: &str = "expo-webhook-test-secret";

/// Bootstraps and activates the first admin; returns an access token.
pub async fn admin_token(a: &App) -> String {
    let link = users::bootstrap_admin(&a.state, ADMIN_EMAIL, "First Admin")
        .await
        .unwrap();
    let res = a
        .call(
            "POST",
            "/auth/activate",
            None,
            Some(json!({ "token": token_from_link(&link), "password": ADMIN_PW })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{:?}", res.body);
    let res = a.login(ADMIN_EMAIL, ADMIN_PW).await;
    assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    res.body["access_token"].as_str().unwrap().to_string()
}

pub fn kigali_today() -> chrono::NaiveDate {
    (chrono::Utc::now() + chrono::Duration::hours(2)).date_naive()
}

/// One payment date, `days` from today, for the whole `amount`.
pub fn due_in(days: i64, amount: &str) -> Value {
    json!([{ "due_date": kigali_today() + chrono::Duration::days(days), "amount": amount }])
}

/// Posts a draft with nothing paid; the total is due in ten days.
pub async fn post_on_credit(a: &App, token: &str, sale: &str, key: Option<&str>) -> Res {
    let total = a.get(&format!("/sales/{sale}"), token).await.body["payable"]
        .as_str()
        .unwrap_or("0")
        .to_string();
    let headers: Vec<(&str, &str)> = key.map(|k| ("idempotency-key", k)).into_iter().collect();
    a.call(
        "POST",
        &format!("/sales/{sale}/post"),
        Some(token),
        Some(json!({ "installments": due_in(10, &total) })),
        &headers,
    )
    .await
}

/// One payment by a single method; `remaining` is what the customer still owes afterwards.
pub fn payment(customer: &str, method: &str, amount: &str, remaining: &str) -> Value {
    json!({
        "customer_id": customer,
        "parts": [{ "method": method, "amount": amount }],
        "installments": if remaining == "0" { json!([]) } else { due_in(10, remaining) },
    })
}

/// A real PNG of the given size, filled with one colour.
pub fn png(width: u32, height: u32, shade: u8) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(width, height, image::Rgb([shade, 120, 60]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

pub fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

/// The main store, as the prod seed creates it; shaped like a `POST /stores` response.
pub async fn main_store(a: &App) -> Res {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO stores (code,name,location,store_type) VALUES ('MAIN','Main','Kigali','MAIN') RETURNING id",
    )
    .fetch_one(&a.state.db)
    .await
    .unwrap();
    Res {
        status: StatusCode::CREATED,
        body: json!({ "id": id }),
        set_cookies: Vec::new(),
    }
}

pub async fn branch_store(pool: &PgPool) -> Uuid {
    sqlx::query_scalar("INSERT INTO stores (code,name,location,store_type) VALUES ('BR1','Branch','Musanze','BRANCH') RETURNING id")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Admin creates a staff user, who activates via the emailed link; returns the user's access token.
pub async fn staff_token(
    a: &App,
    admin: &str,
    role: &str,
    email: &str,
    store: Option<Uuid>,
) -> String {
    let res = a
        .call(
            "POST",
            "/users",
            Some(admin),
            Some(json!({ "role": role, "full_name": "Staff", "email": email, "store_id": store })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    let mail = a.emails_to(email).await;
    assert_eq!(mail.len(), 1);
    let pw = "copper-window7-field";
    let res = a
        .call(
            "POST",
            "/auth/activate",
            None,
            Some(json!({ "token": token_from_link(&mail[0].text), "password": pw })),
            &[],
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    a.login(email, pw).await.body["access_token"]
        .as_str()
        .unwrap()
        .to_string()
}
