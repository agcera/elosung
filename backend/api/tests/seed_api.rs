//! Seeds: prod is re-runnable and creates one admin; dev builds connected data once.
mod common;

use std::{path::Path, sync::Arc};

use elosung_api::seed;
use sqlx::PgPool;

use crate::common::app;

fn company() -> seed::Company {
    seed::load_company(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/company.json"))
        .unwrap()
}

fn admin() -> seed::Admin {
    seed::Admin {
        email: "owner@example.test".into(),
        full_name: "Owner".into(),
    }
}

async fn count(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn prod_seed_sets_company_data_and_one_admin(pool: PgPool) {
    let a = app(pool.clone());
    let link = seed::prod(&a.state, &company(), &admin()).await.unwrap();
    assert!(link.unwrap().contains("/activate?token="));
    let again = seed::prod(&a.state, &company(), &admin()).await.unwrap();
    assert!(again.is_none(), "second run must not create another admin");

    assert_eq!(
        count(&pool, "SELECT count(*) FROM users WHERE role = 'ADMIN'").await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM stores WHERE store_type = 'MAIN'"
        )
        .await,
        1
    );
    let address: String =
        sqlx::query_scalar("SELECT value #>> '{}' FROM settings WHERE key = 'company.address'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(address, company().settings.company_address);
    assert_eq!(count(&pool, "SELECT count(*) FROM products").await, 0);
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn dev_seed_builds_connected_data_once(pool: PgPool) {
    let mut a = app(pool.clone());
    let mut config = (*a.state.config).clone();
    config.cookie_secure = false;
    a.state.config = Arc::new(config);

    let summary = seed::dev(&a.state, &company(), &admin(), "seed-dev-pass-2026")
        .await
        .unwrap();
    assert_eq!(summary.accounts.len(), 6);

    for (table, min) in [
        ("stores", 3),
        ("products", 10),
        ("purchases", 3),
        ("transfers", 2),
        ("customers", 5),
        ("sales", 7),
        ("payments", 5),
        ("proformas", 2),
        ("expenses", 4),
        ("quote_requests", 3),
        ("attachments", 1),
        ("discount_requests", 1),
    ] {
        let n = count(&pool, &format!("SELECT count(*) FROM {table}")).await;
        assert!(n >= min, "{table}: {n} < {min}");
    }
    let err = seed::dev(&a.state, &company(), &admin(), "seed-dev-pass-2026")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("already has products"), "{err}");
}

#[sqlx::test(migrator = "elosung_api::MIGRATOR")]
async fn dev_seed_refuses_production_settings(pool: PgPool) {
    let a = app(pool);
    let err = seed::dev(&a.state, &company(), &admin(), "seed-dev-pass-2026")
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("development databases only"),
        "{err}"
    );
}
