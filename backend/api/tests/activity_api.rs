//! HTTP-level tests for activity tracking: visits, the activity log, usage counts and clean-up.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

async fn ping(a: &App, token: &str, app_id: Uuid, screen: &str) -> StatusCode {
    a.post(
        "/activity/ping",
        token,
        json!({ "app_id": app_id, "platform": "web", "screen": screen }),
    )
    .await
    .status
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

/// Request entries are written after the answer; waits up to 3 s for the first match.
async fn log_until(a: &App, admin: &str, query: &str, found: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..300 {
        let log = a.get(&format!("/activity/log?{query}"), admin).await;
        assert_eq!(log.status, StatusCode::OK, "{:?}", log.body);
        if let Some(e) = log.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| found(e))
        {
            return e.clone();
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("no matching entry for {query}");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn pings_extend_a_visit_and_log_each_screen_once(pool: PgPool) {
    let a = app(pool.clone());
    let admin = admin_token(&a).await;
    let tab = Uuid::now_v7();
    for screen in ["/dashboard", "/dashboard", "/sales", "/sales"] {
        assert_eq!(ping(&a, &admin, tab, screen).await, StatusCode::NO_CONTENT);
    }
    assert_eq!(count(&pool, "SELECT count(*) FROM app_visits").await, 1);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM activity_log WHERE kind = 'SCREEN'"
        )
        .await,
        2
    );

    let now = a.get("/activity/now", &admin).await;
    assert_eq!(now.status, StatusCode::OK, "{:?}", now.body);
    assert_eq!(now.body["online"].as_array().unwrap().len(), 1);
    assert_eq!(now.body["online"][0]["screen"], "/sales");
    assert_eq!(now.body["online"][0]["role"], "ADMIN");
    assert_eq!(now.body["users_today"], 1);

    // After a long silence the user is offline, and the next ping starts another visit.
    sqlx::query("UPDATE app_visits SET started_at = now() - interval '20 minutes', last_seen_at = now() - interval '10 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    let now = a.get("/activity/now", &admin).await;
    assert_eq!(now.body["online"], json!([]));
    assert_eq!(now.body["users_7_days"], 1);
    ping(&a, &admin, tab, "/sales").await;
    assert_eq!(count(&pool, "SELECT count(*) FROM app_visits").await, 2);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn reports_from_the_app_are_checked_and_limited(pool: PgPool) {
    let a = app(pool.clone());
    let admin = admin_token(&a).await;
    let tab = Uuid::now_v7();
    let long = format!("/{}", "x".repeat(200));
    for screen in ["sales", "/activate?token=secret", "/a\nb", long.as_str()] {
        assert_eq!(
            ping(&a, &admin, tab, screen).await,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{screen:?}"
        );
    }
    let huge = json!({ "platform": "web", "screen": "/sales", "message": "x".repeat(5000) });
    assert_eq!(
        a.post("/activity/errors", &admin, huge).await.status,
        StatusCode::PAYLOAD_TOO_LARGE
    );

    let error = json!({ "platform": "ios", "screen": "/sales", "message": "y".repeat(900) });
    for _ in 0..20 {
        let res = a.post("/activity/errors", &admin, error.clone()).await;
        assert_eq!(res.status, StatusCode::NO_CONTENT, "{:?}", res.body);
    }
    assert_eq!(
        a.post("/activity/errors", &admin, error).await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    let entry = log_until(&a, &admin, "kind=APP_ERROR", |_| true).await;
    assert_eq!(entry["detail"].as_str().unwrap().len(), 500);

    let mut refused = false;
    for _ in 0..121 {
        refused = ping(&a, &admin, tab, "/sales").await == StatusCode::TOO_MANY_REQUESTS;
    }
    assert!(refused);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn changes_and_refusals_are_logged_without_record_ids(pool: PgPool) {
    let a = app(pool.clone());
    let admin = admin_token(&a).await;
    let branch = branch_store(&pool).await;
    let mgr = staff_token(
        &a,
        &admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(branch),
    )
    .await;

    let res = a
        .patch(
            &format!("/stores/{branch}"),
            &admin,
            json!({ "name": "New" }),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{:?}", res.body);
    let entry = log_until(&a, &admin, "kind=REQUEST&q=first", |e| {
        e["method"] == "PATCH"
    })
    .await;
    assert_eq!(entry["detail"], "/stores/{id}");
    assert_eq!(entry["status"], 200);
    assert_eq!(entry["full_name"], "First Admin");

    a.get("/audit", &mgr).await;
    let entry = log_until(&a, &admin, "kind=REQUEST&q=staff", |_| true).await;
    assert_eq!(entry["detail"], "/audit");
    assert_eq!(entry["status"], 403);

    // Successful reads are not kept.
    a.get("/stores", &mgr).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM activity_log WHERE method = 'GET' AND status < 400"
        )
        .await,
        0
    );
    assert_eq!(
        a.get("/activity/log?kind=OTHER", &admin).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn usage_counts_different_users_in_every_period(pool: PgPool) {
    let a = app(pool.clone());
    let admin = admin_token(&a).await;
    let branch = branch_store(&pool).await;
    let mgr = staff_token(
        &a,
        &admin,
        "STORE_MANAGER",
        "mgr@example.test",
        Some(branch),
    )
    .await;
    ping(&a, &admin, Uuid::now_v7(), "/dashboard").await;
    ping(&a, &admin, Uuid::now_v7(), "/sales").await;
    ping(&a, &mgr, Uuid::now_v7(), "/dashboard").await;

    for (by, periods) in [
        ("seconds", 20),
        ("minutes", 60),
        ("hours", 24),
        ("days", 30),
        ("weeks", 12),
        ("months", 12),
    ] {
        let res = a.get(&format!("/activity/usage?by={by}"), &admin).await;
        assert_eq!(res.status, StatusCode::OK, "{by}: {:?}", res.body);
        let buckets = res.body.as_array().unwrap();
        assert_eq!(buckets.len(), periods, "{by}");
        let most = buckets.iter().map(|b| b["users"].as_i64().unwrap()).max();
        assert_eq!(most, Some(2), "{by}: two users, three tabs");
        assert_eq!(buckets[0]["users"], 0, "{by}: nobody at the start");
    }

    // A visit counts in every period it touches.
    sqlx::query("UPDATE app_visits SET started_at = now() - interval '3 hours'")
        .execute(&pool)
        .await
        .unwrap();
    let hours = a.get("/activity/usage?by=hours", &admin).await.body;
    let busy = hours.as_array().unwrap().iter().filter(|b| b["users"] == 2);
    assert_eq!(busy.count(), 4);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn old_activity_is_deleted(pool: PgPool) {
    let a = app(pool.clone());
    let admin = admin_token(&a).await;
    ping(&a, &admin, Uuid::now_v7(), "/dashboard").await;
    ping(&a, &admin, Uuid::now_v7(), "/sales").await;
    for sql in [
        "UPDATE activity_log SET occurred_at = now() - interval '91 days' WHERE screen = '/sales'",
        "UPDATE app_visits SET started_at = now() - interval '14 months', last_seen_at = now() - interval '14 months' WHERE screen = '/sales'",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    assert_eq!(elosung_api::activity::purge(&pool).await.unwrap(), 2);
    assert_eq!(count(&pool, "SELECT count(*) FROM app_visits").await, 1);
    assert_eq!(count(&pool, "SELECT count(*) FROM activity_log").await, 1);
}
