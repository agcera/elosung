//! HTTP-level tests for Android builds: only reports signed by Expo count, and only staff read them.

mod common;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::*;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha1::Sha1;
use sqlx::PgPool;
use uuid::Uuid;

fn report(build_number: &str, finished_at: &str, expires_at: &str) -> Value {
    json!({
        "id": Uuid::now_v7(),
        "platform": "android",
        "status": "finished",
        "artifacts": { "buildUrl": format!("https://expo.dev/artifacts/eas/{build_number}.apk") },
        "metadata": { "appVersion": "0.1.0", "appBuildVersion": build_number, "buildProfile": "production" },
        "completedAt": finished_at,
        "expirationDate": expires_at,
    })
}

fn sign(secret: &str, body: &str) -> String {
    let mac = Hmac::<Sha1>::new_from_slice(secret.as_bytes()).unwrap();
    let code = mac.chain_update(body).finalize().into_bytes();
    format!("sha1={}", hex::encode(code))
}

async fn send(a: &App, body: &str, signature: Option<&str>) -> StatusCode {
    let mut req = Request::builder()
        .method("POST")
        .uri("/api/v1/app-builds/expo")
        .header("content-type", "application/json");
    if let Some(s) = signature {
        req = req.header("expo-signature", s);
    }
    a.raw_unauthenticated(req.body(Body::from(body.to_string())).unwrap())
        .await
        .0
}

async fn send_signed(a: &App, body: &Value) -> StatusCode {
    let body = body.to_string();
    send(a, &body, Some(&sign(EXPO_WEBHOOK_SECRET, &body))).await
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn staff_get_the_newest_build_and_customers_do_not(pool: PgPool) {
    let a = app(pool.clone());
    let admin = admin_token(&a).await;
    let none = a.get("/app-builds/latest", &admin).await;
    assert_eq!((none.status, none.body), (StatusCode::OK, Value::Null));

    let newest = report("8", "2027-01-02T10:00:00Z", "2099-01-01T00:00:00Z");
    for body in [
        &newest,
        &newest,
        &report("7", "2027-01-01T10:00:00Z", "2099-01-01T00:00:00Z"),
    ] {
        assert_eq!(send_signed(&a, body).await, StatusCode::NO_CONTENT);
    }
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM app_builds")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(saved, 2, "a repeated report is saved once");

    let marketer = staff_token(&a, &admin, "MARKETER", "mkt@example.test", None).await;
    for token in [&admin, &marketer] {
        let latest = a.get("/app-builds/latest", token).await;
        assert_eq!(latest.status, StatusCode::OK);
        assert_eq!(latest.body["build_number"], "8");
        assert_eq!(
            latest.body["download_url"],
            "https://expo.dev/artifacts/eas/8.apk"
        );
    }
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn reports_without_a_valid_signature_are_refused(pool: PgPool) {
    let a = app(pool.clone());
    let body = report("1", "2027-01-01T10:00:00Z", "2099-01-01T00:00:00Z").to_string();
    let good = sign(EXPO_WEBHOOK_SECRET, &body);
    let other_body = body.replace("1.apk", "2.apk");
    for (body, signature) in [
        (&body, None),
        (&body, Some("sha1=")),
        (&body, Some("sha1=zz")),
        (&body, Some(good.trim_start_matches("sha1="))),
        (&body, Some(sign("another-secret-value", &body).as_str())),
        (&other_body, Some(good.as_str())),
    ] {
        assert_eq!(
            send(&a, body, signature).await,
            StatusCode::UNAUTHORIZED,
            "{signature:?}"
        );
    }
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM app_builds")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(saved, 0);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn only_finished_android_production_builds_from_expo_are_saved(pool: PgPool) {
    let a = app(pool.clone());
    let admin = admin_token(&a).await;
    let with = |path: &str, value: Value| {
        let mut body = report("1", "2027-01-01T10:00:00Z", "2099-01-01T00:00:00Z");
        *body.pointer_mut(path).unwrap() = value;
        body
    };
    for ignored in [
        with("/platform", json!("ios")),
        with("/status", json!("errored")),
        with("/metadata/buildProfile", json!("preview")),
    ] {
        assert_eq!(send_signed(&a, &ignored).await, StatusCode::NO_CONTENT);
    }
    for refused in [
        with("/artifacts/buildUrl", json!("https://evil.test/1.apk")),
        with("/artifacts/buildUrl", Value::Null),
        json!({ "id": 1 }),
    ] {
        assert_eq!(
            send_signed(&a, &refused).await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(a.get("/app-builds/latest", &admin).await.body, Value::Null);

    // A build Expo has deleted keeps its version and loses its link.
    let expired = report("3", "2026-11-01T10:00:00Z", "2026-12-01T10:00:00Z");
    assert_eq!(send_signed(&a, &expired).await, StatusCode::NO_CONTENT);
    let latest = a.get("/app-builds/latest", &admin).await.body;
    assert_eq!(latest["build_number"], "3");
    assert_eq!(latest["download_url"], Value::Null);
}
